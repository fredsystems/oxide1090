// Copyright (C) 2026 Fred Clausen
// SPDX-License-Identifier: GPL-3.0-or-later

//! `cargo xtask` — build and CI orchestration for the oxide1090 workspace.
//!
//! This is a hand-rolled `cargo xtask` binary: no `clap`, no `duct`, no
//! `anyhow` — the crate declares **zero** dependencies (see
//! `Documents/PLAN_01_FOUNDATION.md`, "Cross-Cutting Decisions"). Argument
//! parsing is a handful of string comparisons, and command plans are built
//! as plain data ([`plan::Step`]) so they can be unit-tested without
//! spawning any process.
//!
//! Run it with `cargo xtask <subcommand>`, or `cargo xtask --help` to list
//! the subcommands. All of its terminal output lives in [`report`], the
//! only module allowed to call `println!`/`eprintln!`.

pub mod cli;
pub mod exec;
pub mod plan;
pub mod report;

use std::process::ExitCode;

/// Entry point. Returns an [`ExitCode`] instead of calling
/// `std::process::exit` (denied by `clippy::exit`), so cleanup still runs.
fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match cli::parse(&args) {
        cli::ParseOutcome::Help => {
            report::usage_stdout();
            ExitCode::SUCCESS
        }
        cli::ParseOutcome::NoArgs => {
            report::usage_stderr();
            exit_code_2()
        }
        cli::ParseOutcome::Unknown(token) => {
            report::unknown_subcommand(&token);
            exit_code_2()
        }
        cli::ParseOutcome::ExtraArgs(token) => {
            report::extra_args(&token);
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
