// Copyright (C) 2026 Fred Clausen
// SPDX-License-Identifier: GPL-3.0-or-later

//! `cargo xtask` — build and CI orchestration for the oxide1090 workspace.
//!
//! This is a hand-rolled `cargo xtask` binary: no `clap`, no `duct`, no
//! `anyhow` — the crate declares **zero external** dependencies (see
//! `Documents/PLAN_01_FOUNDATION.md`, "Cross-Cutting Decisions"). Argument
//! parsing is a handful of string comparisons, and command plans are built
//! as plain data ([`plan::Step`]) so they can be unit-tested without
//! spawning any process. All terminal output goes through `oxide1090-log`:
//! echoed command lines and failures on the diagnostic log, `--help` usage
//! on the stdout channel (see [`help`]).
//!
//! Run it with `cargo xtask <subcommand>`, or `cargo xtask --help` to list
//! the subcommands.

mod cli;
mod exec;
mod help;
mod plan;

use std::process::ExitCode;

use oxide1090_log::error;

/// Entry point. Returns an [`ExitCode`] instead of calling
/// `std::process::exit` (denied by `clippy::exit`), so cleanup still runs.
fn main() -> ExitCode {
    oxide1090_log::init_from_env();
    let args: Vec<String> = std::env::args().skip(1).collect();
    match cli::parse(&args) {
        cli::ParseOutcome::Help => {
            help::write_usage(&help::Stdout);
            ExitCode::SUCCESS
        }
        cli::ParseOutcome::NoArgs => {
            help::log_usage_error();
            exit_code_2()
        }
        cli::ParseOutcome::Unknown(token) => {
            error!("unknown subcommand `{token}`");
            help::log_usage_error();
            exit_code_2()
        }
        cli::ParseOutcome::ExtraArgs(token) => {
            error!("unexpected argument(s) after `{token}`");
            exit_code_2()
        }
        cli::ParseOutcome::Run(subcommand) => exec::run_all(&plan::plan(subcommand)),
    }
}

/// The exit code used for every usage error (no arguments, unknown
/// subcommand, or extra arguments after a recognised one).
fn exit_code_2() -> ExitCode {
    ExitCode::from(2)
}
