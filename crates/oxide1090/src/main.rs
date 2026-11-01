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

//! The `oxide1090` binary: readsb's `main` (`readsb.c:3123-3182`) up to the end of
//! `configAfterParse`, the `--structs` shortcut, and `--snip`.
//!
//! The runtime (`modesInit` onward) does not exist yet. Where C would continue, this binary logs
//! `runtime not yet implemented; exiting` and exits 1 (a recorded gap, until Tasks 04 and 05).

mod console;
mod debug_categories;
mod snip;

use std::os::unix::ffi::OsStringExt;
use std::process::ExitCode;

use oxide1090_cli::{
    AfterParse, CommandLine, HostLimits, ParseEnv, VERSION_STRING, after_parse, parse_command_line,
};
use oxide1090_log::{enable_category, error, init_from_env, out};

use console::LogConsole;

/// Runs the program over `argv` (`argv[0]` first) and returns its exit status.
fn run(argv: Vec<Vec<u8>>) -> u8 {
    // `--structs` is checked before anything is parsed. It prints the version line only, since
    // oxide1090's own structs are added by the tasks that introduce them.
    if argv.get(1).is_some_and(|arg| arg == b"--structs") {
        out::err_write(format!("{VERSION_STRING}\n").as_bytes());
        return 0;
    }

    let host = HostLimits::detect();
    let mut console = LogConsole;
    let config = match parse_command_line(argv, &host, &ParseEnv::from_process(), &mut console) {
        CommandLine::Exit(status) => return status,
        CommandLine::Snip(level) => {
            snip::run(level);
            return 0;
        }
        CommandLine::Parsed(config) => config,
    };

    for category in debug_categories::enabled(&config.debug) {
        enable_category(category);
    }

    match after_parse(*config, &host, &mut console) {
        AfterParse::Exit(status) => status,
        AfterParse::Run(_) => {
            error!("runtime not yet implemented; exiting");
            1
        }
    }
}

fn main() -> ExitCode {
    init_from_env();
    let argv = std::env::args_os().map(OsStringExt::into_vec).collect();
    let status = run(argv);
    out::flush();
    out::err_flush();
    ExitCode::from(status)
}
