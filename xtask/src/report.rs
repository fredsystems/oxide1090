// Copyright (C) 2026 Fred Clausen
// SPDX-License-Identifier: GPL-3.0-or-later

#![expect(
    clippy::print_stdout,
    clippy::print_stderr,
    reason = "xtask is a developer CLI; this module is its only output path"
)]

//! All of xtask's terminal output lives here.
//!
//! Every `println!`/`eprintln!` call in the crate is in this module, so the
//! `print_stdout`/`print_stderr` lint exception (denied everywhere else) is
//! scoped to exactly this file.

use std::io;

use crate::cli;

/// Print usage text (`--help`/`-h`) to stdout.
pub(crate) fn usage_stdout() {
    println!("{}", usage_text());
}

/// Print usage text to stderr, used when no subcommand was given at all.
pub(crate) fn usage_stderr() {
    eprintln!("{}", usage_text());
}

/// Report an unrecognised subcommand on stderr, followed by usage text.
pub(crate) fn unknown_subcommand(token: &str) {
    eprintln!("error: unknown subcommand `{token}`");
    eprintln!();
    eprintln!("{}", usage_text());
}

/// Report that extra arguments followed a recognised subcommand.
pub(crate) fn extra_args(subcommand: &str) {
    eprintln!("error: unexpected argument(s) after `{subcommand}`");
}

/// Echo a command line before it runs, mirroring shell `set -x` style.
pub(crate) fn echo_step(program: &str, args: &[&str]) {
    if args.is_empty() {
        println!("+ {program}");
    } else {
        println!("+ {program} {}", args.join(" "));
    }
}

/// Report that a step's child process could not even be spawned.
pub(crate) fn spawn_failed(program: &str, error: &io::Error) {
    eprintln!("error: failed to run `{program}`: {error}");
}

/// Build the usage text listing every subcommand and its aliases.
#[must_use]
fn usage_text() -> String {
    let mut lines = vec![
        "cargo xtask <subcommand>".to_owned(),
        String::new(),
        "Subcommands:".to_owned(),
    ];
    for (name, aliases) in cli::names_and_aliases() {
        let line = if aliases.is_empty() {
            format!("  {name}")
        } else {
            format!("  {name} ({})", aliases.join(", "))
        };
        lines.push(line);
    }
    lines.join("\n")
}
