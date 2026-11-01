// Copyright (C) 2026 Fred Clausen
// SPDX-License-Identifier: GPL-3.0-or-later
//
// Derived from readsb's `argp.c` (`argp_parse`) at the parity commit
// 6a8287d7ad275fd3663918c74e6a7c2765b06a7e. The notice of the original
// follows.
//
//   file:        argp.c
//   description: minimal replacement for GNU Argp library
//   Copyright 2011 Peter Desnoyers, Northeastern University
//   Copyright 2022 Matthias Wirth
//
//   This file is free software; you can redistribute it and/or
//   modify it under the terms of the GNU Lesser General Public
//   License as published by the Free Software Foundation; either
//   version 2.1 of the License, or (at your option) any later version.

//! `argp_parse` (`argp.c:77-173`): the driver that turns [`Getopt`] events
//! into calls to the option handler.
//!
//! The driver owns nothing about what an option means. It answers
//! `-V`/`--version`, `-?`/`--help`, and `--usage` when they are exactly
//! `argv[1]`, runs the getopt loop, reports a getopt-level error with the
//! `Try ...` line, and treats a positional argument as a silent failure. The
//! caller supplies the handler (readsb's `parse_opt`) and decides what to
//! print on [`ArgpOutcome::Failed`] (the `Error parsing ...` and
//! `invoked by:` lines of `parseCommandLine`).

use crate::console::Console;
use crate::getopt::{Getopt, GetoptEvent};
use crate::help::render_help;
use crate::key::OptionKey;
use crate::personality::Personality;
use crate::usage::render_usage;
use crate::version::{VERSION_STRING, basename};

/// What an option handler tells [`argp_parse`] to do next.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HandlerResult {
    /// The option was handled; keep parsing (`return 0`).
    Continue,
    /// The option was not accepted (`ARGP_ERR_UNKNOWN`): stop and fail. Any
    /// message is the handler's own.
    Unknown,
    /// Stop parsing and exit with this status: `parse_opt` calling `exit()`
    /// or `cleanup_and_exit()` in the middle of the loop.
    Exit(u8),
    /// Stop parsing for `--snip=<N>`, which runs readsb's snip filter and
    /// exits; `N` is the option's argument as `atoi` reads it.
    Snip(i32),
}

/// How [`argp_parse`] ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArgpOutcome {
    /// Every argument was consumed and accepted (`argp_parse` returned `0`).
    Parsed,
    /// Parsing failed (`argp_parse` returned `1`): a getopt error, a handler
    /// returning [`HandlerResult::Unknown`], or a positional argument.
    Failed,
    /// The process is to exit with this status now: `--help`, `--usage`,
    /// `--version`, or a handler's [`HandlerResult::Exit`].
    Exit(u8),
    /// The process is to run `--snip` mode with this value, then exit 0.
    Snip(i32),
}

/// Parses the arguments of `getopt` against `personality`'s option table,
/// calling `handler` once per option, in command-line order.
///
/// The handler receives the row's key, its argument (`optarg`), the
/// [`Getopt`] (so `--filter-DF` can edit its own element of `argv`, found
/// through [`Getopt::last_arg_index`]), and the console.
///
/// `argv[1]` is checked first, and only on an exact match: `-V` or
/// `--version` writes [`VERSION_STRING`] and a newline to the stderr
/// channel, `-?` or `--help` writes the help to stdout, and `--usage` writes
/// the usage to stdout. Each yields `Exit(0)` when it is the only argument
/// and `Exit(1)` when anything follows (the output is printed in full
/// either way).
///
/// A getopt error ends parsing after its diagnostic with the `Try ...` line
/// and [`ArgpOutcome::Failed`].
pub fn argp_parse<H>(
    getopt: &mut Getopt,
    personality: Personality,
    console: &mut dyn Console,
    mut handler: H,
) -> ArgpOutcome
where
    H: FnMut(OptionKey, Option<&[u8]>, &mut Getopt, &mut dyn Console) -> HandlerResult,
{
    let rows = personality.options();
    let argc = getopt.argv().len();

    if let Some(first) = getopt.argv().get(1).filter(|_| argc >= 2) {
        let status = u8::from(argc != 2);
        let name = basename(getopt.argv0()).to_vec();
        if first == b"-V" || first == b"--version" {
            let mut line = VERSION_STRING.as_bytes().to_vec();
            line.push(b'\n');
            console.err(&line);
            return ArgpOutcome::Exit(status);
        }
        if first == b"-?" || first == b"--help" {
            console.out(&render_help(personality, &name));
            return ArgpOutcome::Exit(status);
        }
        if first == b"--usage" {
            console.out(&render_usage(personality, &name));
            return ArgpOutcome::Exit(status);
        }
    }

    while let Some(event) = getopt.next(rows, console) {
        match event {
            GetoptEvent::Error => {
                try_line(getopt.argv0(), console);
                return ArgpOutcome::Failed;
            }
            GetoptEvent::Option { row, arg } => {
                // Every row reachable through the table has a key; a row
                // without one is the "unexpected code path" of `argp.c`.
                let Some(key) = rows.get(row).and_then(|row| row.key) else {
                    return ArgpOutcome::Failed;
                };
                match handler(key, arg.as_deref(), getopt, console) {
                    HandlerResult::Continue => {}
                    HandlerResult::Unknown => return ArgpOutcome::Failed,
                    HandlerResult::Exit(status) => return ArgpOutcome::Exit(status),
                    HandlerResult::Snip(value) => return ArgpOutcome::Snip(value),
                }
            }
        }
    }

    if getopt.remaining().is_empty() {
        ArgpOutcome::Parsed
    } else {
        ArgpOutcome::Failed
    }
}

/// `argp.c:141`: the hint printed after a getopt error, with the raw
/// `argv[0]` in both slots.
fn try_line(argv0: &[u8], console: &mut dyn Console) {
    let mut line = Vec::new();
    line.extend_from_slice(b"Try `");
    line.extend_from_slice(argv0);
    line.extend_from_slice(b" --help' or `");
    line.extend_from_slice(argv0);
    line.extend_from_slice(b" --usage' for more information.\n");
    console.err(&line);
}
