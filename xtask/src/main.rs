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
//! echoed command lines and failures on the diagnostic log, `--help` / `-h`
//! / `help` usage on the stdout channel, and -- for every usage error (no
//! arguments, an unknown subcommand, or extra arguments after a recognised
//! one) -- one `error!` line followed by the usage text on the unleveled
//! stderr channel (see [`help`]).
//!
//! Run it with `cargo xtask <subcommand>`, or `cargo xtask help` (or
//! `--help` / `-h`) to list the subcommands.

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
            error!("{}", cli::no_args_message());
            help::write_usage(&help::Stderr);
            exit_code_2()
        }
        cli::ParseOutcome::Unknown(token) => {
            error!("{}", cli::unknown_subcommand_message(&token));
            help::write_usage(&help::Stderr);
            exit_code_2()
        }
        cli::ParseOutcome::ExtraArgs(token) => {
            error!("{}", cli::extra_args_message(&token));
            help::write_usage(&help::Stderr);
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
