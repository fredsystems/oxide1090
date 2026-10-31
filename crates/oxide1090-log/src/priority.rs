// Copyright (C) 2026 Fred Clausen
// SPDX-License-Identifier: GPL-3.0-or-later

//! Whether a diagnostic log line carries journald's `<N>` priority
//! prefix, decided once when [`crate::logger`] is first resolved.
//!
//! This is systemd's own documented detection method
//! (`systemd.exec(5)`, `$JOURNAL_STREAM`): a service launched under
//! systemd with its standard error connected to the journal has a
//! `JOURNAL_STREAM` environment variable set to `"<device>:<inode>"`
//! (both decimal) identifying that stream. Comparing those against the
//! device and inode of the process's own stderr (`fd` 2) tells a program
//! whether stderr itself -- not merely some inherited fd -- is that same
//! journal connection, as opposed to having been redirected to a
//! terminal, file, or pipe.

use std::env;

use crate::stdio;

/// The `JOURNAL_STREAM` environment variable name.
const JOURNAL_STREAM_ENV_VAR: &str = "JOURNAL_STREAM";

/// Whether a diagnostic log line should carry the journald `<N>`
/// priority prefix.
///
/// A named enum instead of a bare `bool`, per the workspace's
/// state-representation rule: the two states read as
/// `PriorityPrefix::Journald` at a call site, not as an unlabelled
/// `true`, and the type is injectable into [`crate::Logger`] for tests.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PriorityPrefix {
    /// stderr is connected to the systemd journal: emit the `<N>`
    /// prefix, as before.
    Journald,
    /// stderr is a terminal, file, or pipe: print just the (optionally
    /// timestamped) message, as readsb does on a terminal.
    Omit,
}

/// Detects whether stderr is connected to the systemd journal right now,
/// reading `JOURNAL_STREAM` and the process's own stderr file descriptor
/// (via [`stdio::stderr_dev_ino`]).
#[must_use]
pub(crate) fn detect_at_startup() -> PriorityPrefix {
    let journal_stream = env::var(JOURNAL_STREAM_ENV_VAR).ok();
    detect(journal_stream.as_deref(), stdio::stderr_dev_ino())
}

/// Decides whether stderr is connected to the systemd journal, given an
/// already-read `JOURNAL_STREAM` value and the device/inode of the
/// process's stderr file descriptor.
///
/// A pure function of its two inputs -- no environment or filesystem
/// access -- so every case (unset, malformed, matching, mismatched) is
/// unit-testable without a real journal connection. The I/O that
/// produces these inputs lives in [`stdio`], next to this crate's other
/// stdio access.
#[must_use]
pub(crate) fn detect(
    journal_stream: Option<&str>,
    stderr_dev_ino: Option<(u64, u64)>,
) -> PriorityPrefix {
    let (Some(journal_stream), Some(stderr_dev_ino)) = (journal_stream, stderr_dev_ino) else {
        return PriorityPrefix::Omit;
    };
    if parse_journal_stream(journal_stream) == Some(stderr_dev_ino) {
        PriorityPrefix::Journald
    } else {
        PriorityPrefix::Omit
    }
}

/// Parses a `JOURNAL_STREAM` value (`"<device>:<inode>"`, both decimal)
/// into `(device, inode)`. `None` for anything else, including a value
/// with extra colons or non-numeric fields.
fn parse_journal_stream(value: &str) -> Option<(u64, u64)> {
    let (device, inode) = value.split_once(':')?;
    Some((device.parse().ok()?, inode.parse().ok()?))
}

#[cfg(test)]
mod tests {
    use super::{PriorityPrefix, detect, parse_journal_stream};

    #[test]
    fn matching_device_and_inode_emits_the_prefix() {
        assert_eq!(
            detect(Some("8:1234"), Some((8, 1234))),
            PriorityPrefix::Journald
        );
    }

    #[test]
    fn mismatched_device_or_inode_omits_the_prefix() {
        assert_eq!(
            detect(Some("8:1234"), Some((8, 9999))),
            PriorityPrefix::Omit
        );
        assert_eq!(
            detect(Some("8:1234"), Some((9, 1234))),
            PriorityPrefix::Omit
        );
    }

    #[test]
    fn unset_journal_stream_omits_the_prefix() {
        assert_eq!(detect(None, Some((8, 1234))), PriorityPrefix::Omit);
    }

    #[test]
    fn unreadable_stderr_metadata_omits_the_prefix() {
        assert_eq!(detect(Some("8:1234"), None), PriorityPrefix::Omit);
    }

    #[test]
    fn malformed_journal_stream_omits_the_prefix() {
        assert_eq!(
            detect(Some("not-a-stream"), Some((8, 1234))),
            PriorityPrefix::Omit
        );
        assert_eq!(detect(Some("8"), Some((8, 1234))), PriorityPrefix::Omit);
        assert_eq!(detect(Some(""), Some((8, 1234))), PriorityPrefix::Omit);
        assert_eq!(
            detect(Some("8:1234:extra"), Some((8, 1234))),
            PriorityPrefix::Omit
        );
    }

    #[test]
    fn parse_journal_stream_accepts_the_documented_format() {
        assert_eq!(parse_journal_stream("8:1234"), Some((8, 1234)));
        assert_eq!(parse_journal_stream("0:0"), Some((0, 0)));
    }

    #[test]
    fn parse_journal_stream_rejects_malformed_values() {
        assert_eq!(parse_journal_stream("8"), None);
        assert_eq!(parse_journal_stream(""), None);
        assert_eq!(parse_journal_stream("8:"), None);
        assert_eq!(parse_journal_stream(":1234"), None);
        assert_eq!(parse_journal_stream("x:1234"), None);
        assert_eq!(parse_journal_stream("8:y"), None);
        assert_eq!(parse_journal_stream("8:1234:extra"), None);
    }
}
