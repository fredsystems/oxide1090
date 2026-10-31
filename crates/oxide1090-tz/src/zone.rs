// Copyright (C) 2026 Fred Clausen
// SPDX-License-Identifier: GPL-3.0-or-later

//! Zone resolution (`TZ` precedence, matching glibc) and the public
//! [`TimeZone`] / [`LocalTime`] types.
//!
//! [`TimeZone::resolve`] (private) is the testable core of
//! [`TimeZone::from_env`]: it takes the `TZ` value, the `TZDIR` value,
//! and the system localtime path as plain parameters instead of reading
//! them itself, so unit tests exercise the full precedence chain without
//! mutating process environment variables -- `std::env::set_var` became
//! `unsafe fn` in the 2024 edition, and `unsafe_code` is forbidden
//! workspace-wide, so this crate's tests cannot use it at all.

use std::env;
use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};

use crate::civil;
use crate::error::TzError;
use crate::posix::{self, PosixRule};
use crate::tzif::{self, LocalTimeType, ParsedTzif, Transition};

const DEFAULT_ZONEINFO_DIR: &str = "/usr/share/zoneinfo";
const SYSTEM_LOCALTIME: &str = "/etc/localtime";

/// Why [`TimeZone::from_env`] fell back to UTC (or made an explicit,
/// non-default choice), for the caller to log later. This crate never
/// prints -- logging is `oxide1090-log`'s job.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FallbackReason {
    /// `TZ` was set to the empty string. glibc treats this the same as
    /// an explicit `TZ=UTC`.
    TzEmpty,
    /// `TZ` named neither a readable, valid `TZif` file nor a valid POSIX
    /// `TZ` string.
    TzInvalid {
        /// The value of `TZ`, with any leading `:` already stripped.
        tz: String,
        /// Why the `TZif` file lookup failed.
        tzif_error: TzError,
        /// Why parsing the same text as a POSIX `TZ` string also failed.
        posix_error: TzError,
    },
    /// `TZ` was not set and the system localtime file could not be read
    /// or parsed as a `TZif` file.
    SystemLocaltimeUnavailable {
        /// Why the system localtime file could not be used.
        error: TzError,
    },
    /// `TZ` was set but is not valid Unicode.
    TzNotUnicode,
}

impl fmt::Display for FallbackReason {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TzEmpty => write!(f, "TZ was empty; using UTC"),
            Self::TzInvalid {
                tz,
                tzif_error,
                posix_error,
            } => write!(
                f,
                "TZ={tz:?} is neither a valid time zone file ({tzif_error}) nor a valid POSIX TZ string ({posix_error}); using UTC"
            ),
            Self::SystemLocaltimeUnavailable { error } => {
                write!(f, "system local time unavailable ({error}); using UTC")
            }
            Self::TzNotUnicode => write!(f, "TZ is not valid Unicode; using UTC"),
        }
    }
}

/// A resolved time zone: `TZif` transition data, a POSIX `TZ` string
/// evaluated directly, or the UTC fallback.
#[derive(Debug, Clone)]
pub struct TimeZone {
    types: Vec<LocalTimeType>,
    transitions: Vec<Transition>,
    footer: Option<PosixRule>,
    fallback_reason: Option<FallbackReason>,
}

fn utc_timezone(fallback_reason: FallbackReason) -> TimeZone {
    TimeZone {
        types: vec![LocalTimeType {
            utc_offset_seconds: 0,
            is_dst: false,
            abbreviation: "UTC".to_owned(),
        }],
        transitions: Vec::new(),
        footer: None,
        fallback_reason: Some(fallback_reason),
    }
}

fn from_parsed_tzif(parsed: ParsedTzif) -> TimeZone {
    TimeZone {
        types: parsed.types,
        transitions: parsed.transitions,
        footer: parsed.footer,
        fallback_reason: None,
    }
}

const fn from_posix_rule(rule: PosixRule) -> TimeZone {
    TimeZone {
        types: Vec::new(),
        transitions: Vec::new(),
        footer: Some(rule),
        fallback_reason: None,
    }
}

fn load_tzif_path(path: &Path) -> Result<ParsedTzif, TzError> {
    let bytes = fs::read(path).map_err(|err| TzError::Io {
        path: path.to_path_buf(),
        message: err.to_string(),
    })?;
    tzif::parse(&bytes)
}

/// Local civil time for a given instant, borrowed from the [`TimeZone`]
/// that produced it -- `local()` never allocates.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LocalTime<'a> {
    /// Proleptic Gregorian year.
    pub year: i64,
    /// Month, `1..=12`.
    pub month: i64,
    /// Day of month, `1..=31`.
    pub day: i64,
    /// Hour, `0..=23`.
    pub hour: i64,
    /// Minute, `0..=59`.
    pub minute: i64,
    /// Second, `0..=59`. Leap seconds are never represented (see the
    /// crate documentation).
    pub second: i64,
    /// Seconds to add to UTC to get this local time (matches `TZif`'s
    /// `utoff` and `struct tm`'s `tm_gmtoff`).
    pub utc_offset_seconds: i32,
    /// The zone abbreviation in effect, e.g. `"CEST"`, `"EST"`, `"UTC"`.
    pub abbreviation: &'a str,
}

impl TimeZone {
    /// Resolves the active time zone from the `TZ` and `TZDIR`
    /// environment variables, matching glibc's precedence: `TZ` unset ->
    /// the system local time file; `TZ` empty -> UTC; `TZ` starting with
    /// `:` or `/` -> that `TZif` file; otherwise `TZ` is first tried as a
    /// zone name under `TZDIR` (or `/usr/share/zoneinfo`), and if no
    /// such file parses, as a POSIX `TZ` string directly; if every path
    /// fails, the result is UTC and [`TimeZone::fallback_reason`]
    /// records why.
    ///
    /// This never fails and never reads the zone again afterwards --
    /// resolve it once at startup and reuse the result.
    #[must_use]
    pub fn from_env() -> Self {
        let tzdir = env::var("TZDIR").ok();
        Self::resolve(
            env::var("TZ"),
            tzdir.as_deref(),
            Path::new(SYSTEM_LOCALTIME),
        )
    }

    /// Builds a [`TimeZone`] directly from `TZif` (RFC 8536) file bytes,
    /// independent of any environment variable. Exists so callers (and
    /// this crate's own system-zoneinfo integration test) can load a
    /// specific zone's data without going through [`TimeZone::from_env`]
    /// -- useful for a configuration override, or for testing against
    /// real zoneinfo data without touching the process environment.
    ///
    /// # Errors
    ///
    /// Returns [`TzError`] if `bytes` is not a well-formed `TZif` file.
    pub fn from_tzif_bytes(bytes: &[u8]) -> Result<Self, TzError> {
        tzif::parse(bytes).map(from_parsed_tzif)
    }

    /// Builds a [`TimeZone`] directly from a POSIX `TZ` string (e.g.
    /// `"CET-1CEST,M3.5.0,M10.5.0/3"`), with no backing `TZif` file.
    ///
    /// # Errors
    ///
    /// Returns [`TzError::InvalidPosixTz`] if `tz` does not match the
    /// POSIX `TZ` grammar.
    pub fn from_posix_tz(tz: &str) -> Result<Self, TzError> {
        posix::parse(tz).map(from_posix_rule)
    }

    fn resolve(
        tz: Result<String, env::VarError>,
        tzdir: Option<&str>,
        system_localtime: &Path,
    ) -> Self {
        match tz {
            Err(env::VarError::NotPresent) => Self::from_system_localtime(system_localtime),
            Err(env::VarError::NotUnicode(_os_string)) => {
                utc_timezone(FallbackReason::TzNotUnicode)
            }
            Ok(value) if value.is_empty() => utc_timezone(FallbackReason::TzEmpty),
            Ok(value) => Self::from_tz_value(&value, tzdir),
        }
    }

    fn from_system_localtime(path: &Path) -> Self {
        match load_tzif_path(path) {
            Ok(parsed) => from_parsed_tzif(parsed),
            Err(error) => utc_timezone(FallbackReason::SystemLocaltimeUnavailable { error }),
        }
    }

    fn from_tz_value(tz: &str, tzdir: Option<&str>) -> Self {
        let spec = tz.strip_prefix(':').unwrap_or(tz);
        let candidate = if spec.starts_with('/') {
            PathBuf::from(spec)
        } else {
            let dir = tzdir.unwrap_or(DEFAULT_ZONEINFO_DIR);
            Path::new(dir).join(spec)
        };

        match load_tzif_path(&candidate) {
            Ok(parsed) => from_parsed_tzif(parsed),
            Err(tzif_error) => match posix::parse(spec) {
                Ok(rule) => from_posix_rule(rule),
                Err(posix_error) => utc_timezone(FallbackReason::TzInvalid {
                    tz: spec.to_owned(),
                    tzif_error,
                    posix_error,
                }),
            },
        }
    }

    /// Local civil time for `unix_seconds` (seconds since the Unix
    /// epoch, UTC, not counting leap seconds).
    #[must_use]
    pub fn local(&self, unix_seconds: i64) -> LocalTime<'_> {
        let (utc_offset_seconds, abbreviation) = self
            .offset_and_abbreviation(unix_seconds)
            .unwrap_or((0, "UTC"));

        let local_seconds = unix_seconds + i64::from(utc_offset_seconds);
        let days = local_seconds.div_euclid(86_400);
        let seconds_of_day = local_seconds.rem_euclid(86_400);
        let (year, month, day) = civil::civil_from_days(days);
        let hour = seconds_of_day / 3600;
        let minute = (seconds_of_day % 3600) / 60;
        let second = seconds_of_day % 60;

        LocalTime {
            year,
            month,
            day,
            hour,
            minute,
            second,
            utc_offset_seconds,
            abbreviation,
        }
    }

    /// Why the last resolution fell back to UTC, or `None` if a real
    /// zone (`TZif` or POSIX) was resolved.
    #[must_use]
    pub const fn fallback_reason(&self) -> Option<&FallbackReason> {
        self.fallback_reason.as_ref()
    }

    /// The UT offset and abbreviation in effect at `unix_seconds`.
    ///
    /// `None` only if an internal invariant this crate otherwise
    /// guarantees at construction time (every stored transition's type
    /// index is in range, and `types` is non-empty whenever it is
    /// consulted) were somehow violated; [`Self::local`] treats that as
    /// UTC rather than panicking.
    fn offset_and_abbreviation(&self, unix_seconds: i64) -> Option<(i32, &str)> {
        if self.transitions.is_empty() {
            if let Some(rule) = &self.footer {
                return Some(rule.resolve(unix_seconds));
            }
            let first = self.types.first()?;
            return Some((first.utc_offset_seconds, first.abbreviation.as_str()));
        }

        let before_first = self
            .transitions
            .first()
            .is_some_and(|transition| unix_seconds < transition.unix_time);
        if before_first {
            let first = self.types.first()?;
            return Some((first.utc_offset_seconds, first.abbreviation.as_str()));
        }

        let split = self
            .transitions
            .partition_point(|transition| transition.unix_time <= unix_seconds);
        let index = split.checked_sub(1)?;
        let is_last = index == self.transitions.len().saturating_sub(1);
        if is_last && let Some(rule) = &self.footer {
            return Some(rule.resolve(unix_seconds));
        }
        let transition = self.transitions.get(index)?;
        let local_type = self.types.get(transition.type_index)?;
        Some((
            local_type.utc_offset_seconds,
            local_type.abbreviation.as_str(),
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::{FallbackReason, TimeZone};
    use crate::error::TzError;
    use std::env;
    use std::ffi::OsString;
    use std::path::Path;

    const BERLIN: &[u8] = include_bytes!("../tests/fixtures/europe_berlin.tzif");
    const NEW_YORK: &[u8] = include_bytes!("../tests/fixtures/america_new_york.tzif");
    const LORD_HOWE: &[u8] = include_bytes!("../tests/fixtures/australia_lord_howe.tzif");
    const UTC: &[u8] = include_bytes!("../tests/fixtures/utc.tzif");

    fn write_fixture(dir: &Path, name: &str, bytes: &[u8]) -> std::path::PathBuf {
        let path = dir.join(name);
        std::fs::write(&path, bytes).expect("writing a temp fixture never fails in tests");
        path
    }

    fn temp_dir(unique: &str) -> std::path::PathBuf {
        let dir =
            env::temp_dir().join(format!("oxide1090-tz-test-{unique}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("creating a temp dir never fails in tests");
        dir
    }

    #[test]
    fn from_tzif_bytes_resolves_the_embedded_berlin_fixture() {
        let tz = TimeZone::from_tzif_bytes(BERLIN).expect("valid TZif");
        assert!(tz.fallback_reason().is_none());
        let before = tz.local(1_679_792_399);
        assert_eq!(before.utc_offset_seconds, 3600);
        assert_eq!(before.abbreviation, "CET");
        let after = tz.local(1_679_792_400);
        assert_eq!(after.utc_offset_seconds, 7200);
        assert_eq!(after.abbreviation, "CEST");
    }

    #[test]
    fn from_tzif_bytes_resolves_new_york_and_lord_howe() {
        let ny = TimeZone::from_tzif_bytes(NEW_YORK).expect("valid TZif");
        assert_eq!(ny.local(1_678_604_399).abbreviation, "EST");
        assert_eq!(ny.local(1_678_604_400).abbreviation, "EDT");

        let lord_howe = TimeZone::from_tzif_bytes(LORD_HOWE).expect("valid TZif");
        let before = lord_howe.local(1_680_361_199);
        assert_eq!(before.utc_offset_seconds, 39_600); // +11:00 (DST)
        let after = lord_howe.local(1_680_361_200);
        assert_eq!(after.utc_offset_seconds, 37_800); // +10:30 (standard)
    }

    #[test]
    fn from_tzif_bytes_resolves_utc() {
        let tz = TimeZone::from_tzif_bytes(UTC).expect("valid TZif");
        let local = tz.local(0);
        assert_eq!(local.utc_offset_seconds, 0);
        assert_eq!(local.abbreviation, "UTC");
        assert_eq!((local.year, local.month, local.day), (1970, 1, 1));
    }

    #[test]
    fn from_posix_tz_resolves_directly() {
        let tz = TimeZone::from_posix_tz("CET-1CEST,M3.5.0,M10.5.0/3").expect("valid");
        assert_eq!(tz.local(1_679_792_399).abbreviation, "CET");
        assert_eq!(tz.local(1_679_792_400).abbreviation, "CEST");
    }

    #[test]
    fn far_future_instant_matches_the_footer_rule_computed_independently() {
        // RFC 8536: times at/after the last transition are governed by
        // the footer. Compare the TZif-parsed zone against a `TimeZone`
        // built straight from that same footer string -- there is no
        // in-process glibc oracle, so this is the self-consistency check
        // the plan calls for.
        let from_file = TimeZone::from_tzif_bytes(BERLIN).expect("valid TZif");
        let from_footer =
            TimeZone::from_posix_tz("CET-1CEST,M3.5.0,M10.5.0/3").expect("matches Berlin's footer");

        // Year 5000 is far past any discrete transition in the fixture.
        let far_future = crate::civil::days_from_civil(5000, 6, 15) * 86_400;
        let a = from_file.local(far_future);
        let b = from_footer.local(far_future);
        assert_eq!(a.utc_offset_seconds, b.utc_offset_seconds);
        assert_eq!(a.abbreviation, b.abbreviation);
    }

    #[test]
    fn resolve_tz_unset_uses_the_system_localtime_path() {
        let dir = temp_dir("unset");
        let path = write_fixture(&dir, "localtime", BERLIN);
        let tz = TimeZone::resolve(Err(env::VarError::NotPresent), None, &path);
        assert!(tz.fallback_reason().is_none());
        assert_eq!(tz.local(1_679_792_400).abbreviation, "CEST");
    }

    #[test]
    fn resolve_tz_unset_and_system_localtime_missing_falls_back_to_utc() {
        let missing = Path::new("/nonexistent/oxide1090-tz-test-localtime");
        let tz = TimeZone::resolve(Err(env::VarError::NotPresent), None, missing);
        assert!(matches!(
            tz.fallback_reason(),
            Some(FallbackReason::SystemLocaltimeUnavailable { .. })
        ));
        assert_eq!(tz.local(0).abbreviation, "UTC");
    }

    #[test]
    fn resolve_tz_empty_is_utc_with_a_recorded_reason() {
        let tz = TimeZone::resolve(Ok(String::new()), None, Path::new("/unused"));
        assert_eq!(tz.fallback_reason(), Some(&FallbackReason::TzEmpty));
        assert_eq!(tz.local(0).abbreviation, "UTC");
    }

    #[test]
    fn resolve_tz_not_unicode_is_utc_with_a_recorded_reason() {
        let tz = TimeZone::resolve(
            Err(env::VarError::NotUnicode(OsString::from("not-unicode"))),
            None,
            Path::new("/unused"),
        );
        assert_eq!(tz.fallback_reason(), Some(&FallbackReason::TzNotUnicode));
    }

    #[test]
    fn resolve_tz_absolute_path_loads_that_file_directly() {
        let dir = temp_dir("abs");
        let path = write_fixture(&dir, "lord_howe", LORD_HOWE);
        let tz = TimeZone::resolve(
            Ok(path.to_string_lossy().into_owned()),
            None,
            Path::new("/unused"),
        );
        assert!(tz.fallback_reason().is_none());
        assert_eq!(tz.local(1_680_361_200).utc_offset_seconds, 37_800);
    }

    #[test]
    fn resolve_tz_leading_colon_is_stripped() {
        let dir = temp_dir("colon");
        let path = write_fixture(&dir, "new_york", NEW_YORK);
        let spec = format!(":{}", path.display());
        let tz = TimeZone::resolve(Ok(spec), None, Path::new("/unused"));
        assert!(tz.fallback_reason().is_none());
        assert_eq!(tz.local(1_678_604_400).abbreviation, "EDT");
    }

    #[test]
    fn resolve_tz_name_is_looked_up_under_tzdir() {
        let dir = temp_dir("tzdir");
        let path = write_fixture(&dir, "Europe-Berlin-Alias", BERLIN);
        let name = path
            .file_name()
            .expect("has a file name")
            .to_string_lossy()
            .into_owned();
        let tzdir = dir.to_string_lossy().into_owned();
        let tz = TimeZone::resolve(Ok(name), Some(tzdir.as_str()), Path::new("/unused"));
        assert!(tz.fallback_reason().is_none());
        assert_eq!(tz.local(1_679_792_400).abbreviation, "CEST");
    }

    #[test]
    fn resolve_tz_falls_back_to_posix_string_when_no_file_matches() {
        let tz = TimeZone::resolve(
            Ok("CET-1CEST,M3.5.0,M10.5.0/3".to_owned()),
            Some("/nonexistent/zoneinfo/dir"),
            Path::new("/unused"),
        );
        assert!(tz.fallback_reason().is_none());
        assert_eq!(tz.local(1_679_792_400).abbreviation, "CEST");
    }

    #[test]
    fn resolve_tz_invalid_everything_falls_back_to_utc_with_both_errors() {
        let tz = TimeZone::resolve(
            Ok("not a real zone or posix string!!".to_owned()),
            Some("/nonexistent/zoneinfo/dir"),
            Path::new("/unused"),
        );
        let reason = tz.fallback_reason().expect("falls back");
        assert!(matches!(
            reason,
            FallbackReason::TzInvalid {
                tzif_error: TzError::Io { .. },
                ..
            }
        ));
        assert_eq!(tz.local(0).abbreviation, "UTC");
    }

    #[test]
    fn fallback_reason_display_is_non_empty() {
        let reasons = [
            FallbackReason::TzEmpty,
            FallbackReason::TzNotUnicode,
            FallbackReason::SystemLocaltimeUnavailable {
                error: TzError::BadMagic,
            },
            FallbackReason::TzInvalid {
                tz: "bogus".to_owned(),
                tzif_error: TzError::BadMagic,
                posix_error: TzError::InvalidPosixTz { reason: "bad" },
            },
        ];
        for reason in reasons {
            assert_ne!(reason.to_string().len(), 0);
        }
    }
}
