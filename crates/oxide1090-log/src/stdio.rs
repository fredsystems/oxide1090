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

use std::fs;
use std::io;
use std::os::unix::fs::MetadataExt as _;

/// The process's stderr handle, for [`crate::sink::StderrSink`].
pub(crate) fn stderr() -> io::Stderr {
    io::stderr()
}

/// The process's stdout handle, for the default [`crate::out`] channel.
pub(crate) fn stdout() -> io::Stdout {
    io::stdout()
}

/// The device and inode of the process's stderr file descriptor, read
/// from `/proc/self/fd/2`, for [`crate::priority`]'s `JOURNAL_STREAM`
/// comparison. `None` if that path cannot be read (e.g. no `/proc`, or
/// fd 2 closed).
pub(crate) fn stderr_dev_ino() -> Option<(u64, u64)> {
    let metadata = fs::metadata("/proc/self/fd/2").ok()?;
    Some((metadata.dev(), metadata.ino()))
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

    #[test]
    fn stderr_dev_ino_matches_fstat_of_the_same_fd() {
        use std::os::unix::fs::MetadataExt as _;

        let expected = std::fs::metadata("/proc/self/fd/2").expect("fd 2 is open under test");
        let actual = super::stderr_dev_ino().expect("fd 2 is open under test");
        assert_eq!(actual, (expected.dev(), expected.ino()));
    }
}
