// Copyright (C) 2026 Fred Clausen
// SPDX-License-Identifier: GPL-3.0-or-later

//! The single error type this crate returns on failure.

use std::error::Error;
use std::fmt;
use std::path::PathBuf;

/// Why loading or parsing a time zone failed.
///
/// There is exactly one error type for the whole crate: `TZif` parsing,
/// POSIX `TZ` string parsing, and zone-file I/O all return
/// `Result<_, TzError>`. [`crate::TimeZone::from_env`] never returns this
/// type directly -- it is infallible and falls back to UTC, recording the
/// error (if any) in [`crate::FallbackReason`] instead.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TzError {
    /// Reading the zone file at `path` failed (not found, permission
    /// denied, not a regular file, ...). `message` is `io::Error`'s
    /// `Display` text, captured as a string since `io::Error` itself is
    /// neither `Clone` nor `PartialEq`.
    Io {
        /// The path that could not be read.
        path: PathBuf,
        /// `io::Error`'s rendered message.
        message: String,
    },
    /// The first four bytes were not the `TZif` magic number `b"TZif"`.
    BadMagic,
    /// The version byte was not `0x00` (version 1), `b'2'`, or `b'3'`.
    UnsupportedVersion(u8),
    /// The buffer ended before a required field could be read.
    Truncated,
    /// A header count field could not be represented as `usize` on this
    /// platform, or was zero where the format forbids it (`typecnt`,
    /// `charcnt`).
    InvalidCount {
        /// The header field's name, e.g. `"typecnt"`.
        field: &'static str,
    },
    /// A transition's type index was outside `[0, typecnt)`.
    InvalidTypeIndex,
    /// A local time type record was malformed: an `(is)dst` flag that was
    /// neither `0` nor `1`, a designation index outside `[0, charcnt)`,
    /// a designation with no NUL terminator at or after its index, a
    /// designation that is not valid UTF-8, or a UT offset of exactly
    /// `-2^31` (reserved by RFC 8536 so 32-bit readers can negate it
    /// without overflow).
    InvalidLocalTimeType,
    /// Transition times were not in strictly ascending order, as
    /// RFC 8536 §3.2 requires.
    InvalidTransitionOrder,
    /// A POSIX `TZ` string -- whether the `TZif` footer or a `TZ` value
    /// parsed directly -- was syntactically invalid. `reason` is a short,
    /// fixed explanation; it never echoes the untrusted input itself.
    InvalidPosixTz {
        /// A short, fixed description of what did not parse.
        reason: &'static str,
    },
    /// `TZ` was present but not valid Unicode, so it could not be
    /// interpreted as a path or a POSIX `TZ` string.
    TzNotUnicode,
}

impl fmt::Display for TzError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io { path, message } => {
                write!(f, "reading time zone file {}: {message}", path.display())
            }
            Self::BadMagic => write!(f, "not a TZif file: bad magic number"),
            Self::UnsupportedVersion(version) => {
                write!(f, "unsupported TZif version byte {version:#04x}")
            }
            Self::Truncated => write!(f, "TZif data ended before a required field was read"),
            Self::InvalidCount { field } => {
                write!(f, "TZif header field {field} is invalid")
            }
            Self::InvalidTypeIndex => {
                write!(f, "TZif transition type index is out of range")
            }
            Self::InvalidLocalTimeType => {
                write!(f, "TZif local time type record is malformed")
            }
            Self::InvalidTransitionOrder => {
                write!(f, "TZif transition times are not strictly ascending")
            }
            Self::InvalidPosixTz { reason } => {
                write!(f, "invalid POSIX TZ string: {reason}")
            }
            Self::TzNotUnicode => write!(f, "TZ environment variable is not valid Unicode"),
        }
    }
}

impl Error for TzError {}

#[cfg(test)]
mod tests {
    use super::TzError;
    use std::path::PathBuf;

    #[test]
    fn display_messages_are_non_empty_and_distinct() {
        let variants = [
            TzError::Io {
                path: PathBuf::from("/etc/localtime"),
                message: "not found".to_owned(),
            },
            TzError::BadMagic,
            TzError::UnsupportedVersion(9),
            TzError::Truncated,
            TzError::InvalidCount { field: "typecnt" },
            TzError::InvalidTypeIndex,
            TzError::InvalidLocalTimeType,
            TzError::InvalidTransitionOrder,
            TzError::InvalidPosixTz { reason: "bad" },
            TzError::TzNotUnicode,
        ];
        let rendered: Vec<String> = variants.iter().map(ToString::to_string).collect();
        for message in &rendered {
            assert_ne!(message.len(), 0);
        }
        for (i, a) in rendered.iter().enumerate() {
            for b in rendered.iter().skip(i + 1) {
                assert_ne!(a, b);
            }
        }
    }

    #[test]
    fn implements_std_error() {
        fn assert_error<E: std::error::Error>() {}
        assert_error::<TzError>();
    }

    #[test]
    fn is_clone_and_eq() {
        let original = TzError::BadMagic;
        assert_eq!(original.clone(), original);
    }
}
