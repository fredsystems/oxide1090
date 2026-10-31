// Copyright (C) 2026 Fred Clausen
// SPDX-License-Identifier: GPL-3.0-or-later

//! Log levels, their `OXIDE1090_LOG` text form, and their journald `<N>`
//! priority prefix.

/// A diagnostic log level, ordered from most to least severe.
///
/// A message at a given level is emitted only when the active
/// [`Level`] (set via [`crate::init`] / [`crate::init_from_env`]) is at
/// least as verbose, i.e. `message.severity() <= active.severity()`. See
/// [`Level::severity`] -- ordering is by severity, not derived from
/// declaration order, so it is independent of how the variants are listed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Level {
    /// Unrecoverable or operator-actionable failures. Journald `<3>`.
    Error,
    /// Recoverable problems worth an operator's attention. Journald `<4>`.
    Warn,
    /// Normal operational messages. Journald `<6>`. The default level.
    Info,
    /// Verbose diagnostic detail. Journald `<7>`.
    Debug,
    /// The most verbose diagnostic detail. Journald `<7>`.
    Trace,
}

impl Level {
    /// Numeric severity: `0` (most severe, [`Level::Error`]) through `4`
    /// (most verbose, [`Level::Trace`]). Lower is more severe.
    ///
    /// Hand-written instead of relying on the `#[derive(PartialOrd, Ord)]`
    /// discriminant order so the mapping survives any future reordering of
    /// the enum's variants, and so it never needs an `as` cast
    /// (`as_conversions` is denied workspace-wide).
    #[must_use]
    pub(crate) const fn severity(self) -> u8 {
        match self {
            Self::Error => 0,
            Self::Warn => 1,
            Self::Info => 2,
            Self::Debug => 3,
            Self::Trace => 4,
        }
    }

    /// The journald priority prefix for this level, e.g. `"<3>"`.
    #[must_use]
    pub(crate) const fn journald_prefix(self) -> &'static str {
        match self {
            Self::Error => "<3>",
            Self::Warn => "<4>",
            Self::Info => "<6>",
            Self::Debug | Self::Trace => "<7>",
        }
    }

    /// Parses an `OXIDE1090_LOG` value, case-insensitively.
    ///
    /// Returns `None` for any value other than `error`, `warn`, `info`,
    /// `debug`, or `trace` (ignoring case); the caller decides the
    /// fallback.
    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        match value.to_ascii_lowercase().as_str() {
            "error" => Some(Self::Error),
            "warn" => Some(Self::Warn),
            "info" => Some(Self::Info),
            "debug" => Some(Self::Debug),
            "trace" => Some(Self::Trace),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Level;

    #[test]
    fn severity_is_lowest_for_error_and_highest_for_trace() {
        assert_eq!(Level::Error.severity(), 0);
        assert_eq!(Level::Trace.severity(), 4);
        assert!(Level::Error.severity() < Level::Warn.severity());
        assert!(Level::Warn.severity() < Level::Info.severity());
        assert!(Level::Info.severity() < Level::Debug.severity());
        assert!(Level::Debug.severity() < Level::Trace.severity());
    }

    #[test]
    fn journald_prefixes_match_the_documented_priorities() {
        assert_eq!(Level::Error.journald_prefix(), "<3>");
        assert_eq!(Level::Warn.journald_prefix(), "<4>");
        assert_eq!(Level::Info.journald_prefix(), "<6>");
        assert_eq!(Level::Debug.journald_prefix(), "<7>");
        assert_eq!(Level::Trace.journald_prefix(), "<7>");
    }

    #[test]
    fn parse_is_case_insensitive() {
        assert_eq!(Level::parse("error"), Some(Level::Error));
        assert_eq!(Level::parse("WARN"), Some(Level::Warn));
        assert_eq!(Level::parse("Info"), Some(Level::Info));
        assert_eq!(Level::parse("DeBuG"), Some(Level::Debug));
        assert_eq!(Level::parse("TRACE"), Some(Level::Trace));
    }

    #[test]
    fn parse_rejects_unknown_values() {
        assert_eq!(Level::parse("verbose"), None);
        assert_eq!(Level::parse(""), None);
        assert_eq!(Level::parse("info "), None);
    }
}
