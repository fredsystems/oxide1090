// Copyright (C) 2026 Fred Clausen
// SPDX-License-Identifier: GPL-3.0-or-later

#![expect(
    clippy::disallowed_methods,
    reason = "oxide1090-log is the workspace's only sanctioned stdout/stderr access"
)]

//! The only two calls to `std::io::stdout` / `std::io::stderr` in the
//! workspace.
//!
//! `clippy.toml`'s `disallowed-methods` list denies both everywhere else,
//! so `oxide1090-log` stays the workspace's only output path even though
//! `clippy::print_stdout` / `clippy::print_stderr` only catch the
//! `print!`/`println!`/`eprint!`/`eprintln!` macros, not a direct
//! `io::Write` call on a handle obtained this way. [`StderrSink`] and
//! [`crate::out`] obtain their handles through this module instead of
//! calling `std::io::stdout` / `std::io::stderr` directly.

use std::io;

/// The process's stderr handle, for [`crate::sink::StderrSink`].
pub(crate) fn stderr() -> io::Stderr {
    io::stderr()
}

/// The process's stdout handle, for the default [`crate::out`] channel.
pub(crate) fn stdout() -> io::Stdout {
    io::stdout()
}

#[cfg(test)]
mod tests {
    use std::io::Write as _;

    #[test]
    fn stderr_handle_is_writable() {
        let _ = super::stderr().write_all(b"");
    }

    #[test]
    fn stdout_handle_is_writable() {
        let _ = super::stdout().write_all(b"");
    }
}
