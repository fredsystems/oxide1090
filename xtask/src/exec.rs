// Copyright (C) 2026 Fred Clausen
// SPDX-License-Identifier: GPL-3.0-or-later

//! Executes a [`crate::plan::Step`] plan: echoes each command before running
//! it with `std::process::Command`, stopping at the first failure and
//! propagating its exit status.

use std::process::{Command, ExitCode, ExitStatus};

use crate::plan::Step;
use crate::report;

/// Runs every step in order, stopping at (and returning the exit code of)
/// the first failure. Returns `ExitCode::SUCCESS` once every step succeeds.
#[must_use]
pub(crate) fn run_all(steps: &[Step]) -> ExitCode {
    for step in steps {
        report::echo_step(step.program, &step.args);
        match Command::new(step.program).args(&step.args).status() {
            Ok(status) if status.success() => {}
            Ok(status) => return exit_code_from_status(status),
            Err(error) => {
                report::spawn_failed(step.program, &error);
                return ExitCode::FAILURE;
            }
        }
    }
    ExitCode::SUCCESS
}

/// Translate a failed child's [`ExitStatus`] into an [`ExitCode`].
///
/// A normal exit propagates its numeric code, clamped into `u8` the same way
/// a POSIX shell clamps exit codes above 255. A child killed by a signal has
/// no exit code at all (`status.code()` is `None` on Unix); that maps to a
/// generic failure.
fn exit_code_from_status(status: ExitStatus) -> ExitCode {
    status.code().map_or(ExitCode::FAILURE, |code| {
        u8::try_from(code).map_or(ExitCode::FAILURE, ExitCode::from)
    })
}
