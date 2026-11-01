// Copyright (C) 2026 Fred Clausen
// SPDX-License-Identifier: GPL-3.0-or-later
//
// Derived from readsb's `readsb.c` at the parity commit
// 6a8287d7ad275fd3663918c74e6a7c2765b06a7e. The notices of the original follow.
//
// Part of readsb, a Mode-S/ADSB/TIS message decoder.
//
// readsb.c: main program & miscellany
//
// Copyright (c) 2019 Michael Wolf <michael@mictronics.de>
//
// This code is based on a detached fork of dump1090-fa.
//
// Copyright (c) 2014-2016 Oliver Jowett <oliver@mutability.co.uk>
//
// This file is free software: you can redistribute it and/or modify
// it under the terms of the GNU General Public License as published by
// the Free Software Foundation, either version 3 of the License, or
// any later version.
//
// This file is distributed in the hope that it will be useful, but
// WITHOUT ANY WARRANTY; without even the implied warranty of
// MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the GNU
// General Public License for more details.
//
// You should have received a copy of the GNU General Public License
// along with this program.  If not, see <http://www.gnu.org/licenses/>.
//
// This file incorporates work covered by the following copyright and
// license:
//
// Copyright (C) 2012 by Salvatore Sanfilippo <antirez@gmail.com>
//
// All rights reserved.
//
// Redistribution and use in source and binary forms, with or without
// modification, are permitted provided that the following conditions are
// met:
//
//  *  Redistributions of source code must retain the above copyright
//     notice, this list of conditions and the following disclaimer.
//
//  *  Redistributions in binary form must reproduce the above copyright
//     notice, this list of conditions and the following disclaimer in the
//     documentation and/or other materials provided with the distribution.
//
// THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS
// "AS IS" AND ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT
// LIMITED TO, THE IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS FOR
// A PARTICULAR PURPOSE ARE DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT
// HOLDER OR CONTRIBUTORS BE LIABLE FOR ANY DIRECT, INDIRECT, INCIDENTAL,
// SPECIAL, EXEMPLARY, OR CONSEQUENTIAL DAMAGES (INCLUDING, BUT NOT
// LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR SERVICES; LOSS OF USE,
// DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER CAUSED AND ON ANY
// THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY, OR TORT
// (INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE
// OF THIS SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.

//! `parseCommandLine` (`readsb.c:2494-2576`): picks the personality, runs the option parser over the
//! command line, and prints the lines that follow it.
//!
//! The environment is an argument, not something this module reads while parsing: the one variable
//! that matters, `POSIXLY_CORRECT`, arrives as a [`ParseEnv`] ([`ParseEnv::from_process`] reads it
//! for a real process).

use crate::argp::{ArgpOutcome, argp_parse};
use crate::config::Config;
use crate::console::Console;
use crate::getopt::{Getopt, Ordering};
use crate::handlers::parse_opt;
use crate::host::HostLimits;
use crate::personality::Personality;
use crate::version::VERSION_STRING;

/// `net_connector_delay` for viewadsb, in milliseconds (`readsb.c:2505`).
const VIEWADSB_CONNECTOR_DELAY: i64 = 5 * 1000;

/// Whether `POSIXLY_CORRECT` is in the environment. glibc's `getopt` only asks whether it is set,
/// whatever its value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PosixlyCorrect {
    /// The variable is set: scanning stops at the first non-option.
    Set,
    /// The variable is not set: options may follow non-options.
    Unset,
}

/// The parts of the process environment [`parse_command_line`] depends on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ParseEnv {
    /// `POSIXLY_CORRECT`, which decides whether `argv` is permuted.
    pub posixly_correct: PosixlyCorrect,
}

impl ParseEnv {
    /// The environment of this process.
    #[must_use]
    pub fn from_process() -> Self {
        Self {
            posixly_correct: if std::env::var_os("POSIXLY_CORRECT").is_some() {
                PosixlyCorrect::Set
            } else {
                PosixlyCorrect::Unset
            },
        }
    }
}

/// How [`parse_command_line`] ended.
#[derive(Debug, Clone, PartialEq)]
pub enum CommandLine {
    /// The command line was accepted; [`after_parse`](crate::after_parse) comes next.
    Parsed(Box<Config>),
    /// readsb stops now and exits with this status: a failed parse (`1`, after the error lines),
    /// `--help`, `--usage`, `--version`, or an option that exits.
    Exit(u8),
    /// readsb runs its `--snip` filter with this level, then exits 0.
    Snip(i32),
}

/// `parseCommandLine`: `argv` is the whole command line, `argv[0]` first.
///
/// This is where readsb's `main` calls `configSetDefaults` too, so `host` supplies the open-file
/// limit for [`Config::defaults`], whose warnings come first on `console`. Then, as C does:
///
/// - the personality is chosen from `argv[0]`, and viewadsb's fields are preset (`viewadsb`, `net`,
///   `net_only`, `interactive`, `quiet`, and a 5 s `net_connector_delay`; its default connector is
///   left to [`after_parse`](crate::after_parse));
/// - the options are parsed, in order;
/// - a failure prints `Error parsing ...` and `invoked by: <argv>` (as permuted and edited by the
///   parse) and ends in `CommandLine::Exit(1)`; and
/// - success prints `invoked by:`, the timestamped `<readsb|viewadsb> starting up.` line, and
///   [`VERSION_STRING`].
#[must_use]
pub fn parse_command_line(
    argv: Vec<Vec<u8>>,
    host: &HostLimits,
    env: &ParseEnv,
    console: &mut dyn Console,
) -> CommandLine {
    let argv0 = argv.first().map_or(&[][..], Vec::as_slice);
    let personality = Personality::from_argv0(argv0);
    let mut config = Config::defaults(personality, host, console);
    if personality == Personality::Viewadsb {
        config.decode.viewadsb = true;
        config.net.net = true;
        config.net.net_only = true;
        config.decode.interactive = true;
        config.decode.quiet = true;
        config.net.net_connector_delay = VIEWADSB_CONNECTOR_DELAY;
    }

    let ordering = match env.posixly_correct {
        PosixlyCorrect::Set => Ordering::RequireOrder,
        PosixlyCorrect::Unset => Ordering::Permute,
    };
    let mut getopt = Getopt::new(argv, ordering);
    let outcome = argp_parse(
        &mut getopt,
        personality,
        console,
        |key, arg, getopt, console| parse_opt(key, arg, &mut config, getopt, console),
    );
    match outcome {
        ArgpOutcome::Failed => {
            console.err(
                b"Error parsing the given command line parameters, check readsb --usage and readsb --help for valid parameters.\n",
            );
            print_commandline(getopt.argv(), console);
            CommandLine::Exit(1)
        }
        ArgpOutcome::Exit(status) => CommandLine::Exit(status),
        ArgpOutcome::Snip(level) => CommandLine::Snip(level),
        ArgpOutcome::Parsed => {
            print_commandline(getopt.argv(), console);
            console.log_timestamped(&format!("{} starting up.", personality.starting_up_name()));
            console.err(format!("{VERSION_STRING}\n").as_bytes());
            CommandLine::Parsed(Box::new(config))
        }
    }
}

/// `print_commandline` (`readsb.c:1421-1430`): `invoked by:` and the arguments, separated by single
/// spaces.
fn print_commandline(argv: &[Vec<u8>], console: &mut dyn Console) {
    let mut line = b"invoked by: ".to_vec();
    line.extend_from_slice(&argv.join(&b' '));
    line.push(b'\n');
    console.err(&line);
}
