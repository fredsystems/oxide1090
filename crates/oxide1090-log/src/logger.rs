// Copyright (C) 2026 Fred Clausen
// SPDX-License-Identifier: GPL-3.0-or-later

//! [`Logger`]: the non-global type holding a diagnostic log's
//! configuration (level, enabled categories), sink, clock, and resolved
//! time zone. The crate-level macros route through one global `Logger`
//! instance; tests construct their own so assertions never race on
//! shared, global atomics.

use std::fmt;
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU64, Ordering};

use oxide1090_tz::{FallbackReason, TimeZone};

use crate::buffer::LineBuffer;
use crate::category::Category;
use crate::clock::Clock;
use crate::level::Level;
use crate::priority::PriorityPrefix;
use crate::rate_limit::RateLimited;
use crate::sink::Sink;

/// Whether a log line carries readsb's `[YYYY-MM-DD HH:MM:SS.mmm ZONE] `
/// timestamp prefix (mirroring `log_with_timestamp` in `util.c`), or not
/// (mirroring plain `fprintf(stderr, ...)` calls).
///
/// A named enum instead of a bare `bool`, per the workspace's
/// state-representation rule: the two states read as `Timestamp::Local`
/// at a macro call site, not as an unlabelled `true`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Timestamp {
    /// No timestamp prefix.
    Plain,
    /// The local-time timestamp prefix, via [`TimeZone::local`].
    Local,
}

/// Holds one diagnostic log's configuration and destinations.
///
/// Generic over its [`Sink`] and [`Clock`] so the production singleton
/// (stderr, the system clock) and a test instance (an in-memory capture
/// sink, a fixed clock) are the same code path with no indirection
/// overhead. Every macro in this crate (`error!`, `warn!`, `debug_cat!`,
/// ...) routes through [`crate::logger`]'s global `Logger`; construct a
/// `Logger` directly to unit-test formatting and gating logic without
/// touching that shared global state.
#[derive(Debug)]
pub struct Logger<S: Sink, C: Clock> {
    level: AtomicU8,
    categories: AtomicU64,
    sink: S,
    clock: C,
    timezone: TimeZone,
    priority: PriorityPrefix,
    noted_fallback: AtomicBool,
}

impl<S: Sink, C: Clock> Logger<S, C> {
    /// Builds a `Logger` at `level` with no categories enabled.
    ///
    /// `priority` decides whether emitted lines carry the journald `<N>`
    /// prefix; the global logger resolves it once at startup (see
    /// [`crate::priority::detect_at_startup`]), and tests inject either
    /// variant directly. If `timezone.fallback_reason()` is `Some` and
    /// `level` is `Debug` or more verbose, this emits one `debug!` line
    /// describing it immediately; otherwise the line waits for
    /// [`Logger::set_level`] to raise the level (see
    /// [`Logger::maybe_note_fallback`]). glibc falls back to UTC silently,
    /// so the default level prints nothing.
    #[must_use]
    pub fn new(
        sink: S,
        clock: C,
        timezone: TimeZone,
        level: Level,
        priority: PriorityPrefix,
    ) -> Self {
        let logger = Self {
            level: AtomicU8::new(level.severity()),
            categories: AtomicU64::new(0),
            sink,
            clock,
            timezone,
            priority,
            noted_fallback: AtomicBool::new(false),
        };
        logger.maybe_note_fallback(logger.timezone.fallback_reason());
        logger
    }

    /// Sets the active level, used by [`crate::init`] / [`crate::init_from_env`].
    ///
    /// The global logger is constructed at the default level, before the
    /// level from `OXIDE1090_LOG` is known, so this is also where a
    /// pending time zone fallback note is emitted once the new level
    /// admits it (see [`Logger::maybe_note_fallback`]).
    pub fn set_level(&self, level: Level) {
        self.level.store(level.severity(), Ordering::Relaxed);
        self.maybe_note_fallback(self.timezone.fallback_reason());
    }

    /// The active level.
    #[must_use]
    pub fn level(&self) -> Level {
        severity_to_level(self.level.load(Ordering::Relaxed))
    }

    /// Whether a message at `level` would be emitted right now. Costs one
    /// relaxed atomic load; used by the logging macros to skip formatting
    /// arguments entirely when the answer is `false`.
    #[must_use]
    pub fn level_enabled(&self, level: Level) -> bool {
        level.severity() <= self.level.load(Ordering::Relaxed)
    }

    /// Enables one debug [`Category`], in addition to any already
    /// enabled.
    pub fn enable_category(&self, category: Category) {
        self.categories.fetch_or(category.bit(), Ordering::Relaxed);
    }

    /// Whether `category` is enabled right now.
    #[must_use]
    pub fn category_enabled(&self, category: Category) -> bool {
        self.categories.load(Ordering::Relaxed) & category.bit() != 0
    }

    /// Logs `args` at `level`, with or without the timestamp prefix, if
    /// `level` is enabled.
    pub fn log(&self, level: Level, timestamp: Timestamp, args: fmt::Arguments<'_>) {
        if self.level_enabled(level) {
            self.emit(level, timestamp, args);
        }
    }

    /// Logs `args` under `category`'s debug gate, regardless of the
    /// active level, if `category` is enabled.
    pub fn log_category(&self, category: Category, timestamp: Timestamp, args: fmt::Arguments<'_>) {
        if self.category_enabled(category) {
            self.emit(Level::Debug, timestamp, args);
        }
    }

    /// Logs `args` at `level`, through `rate`, if `level` is enabled and
    /// `rate` allows a line right now. When it does, and calls were
    /// suppressed since the last emitted line, appends
    /// `" (suppressed N earlier message(s))"` to the line.
    pub fn log_rate_limited(
        &self,
        level: Level,
        rate: &RateLimited,
        timestamp: Timestamp,
        args: fmt::Arguments<'_>,
    ) {
        if !self.level_enabled(level) {
            return;
        }
        let now = self.clock.now_unix_millis();
        if let Some(suppressed) = rate.gate(now) {
            self.emit_with_suppressed(level, timestamp, args, suppressed);
        }
    }

    fn emit(&self, level: Level, timestamp: Timestamp, args: fmt::Arguments<'_>) {
        self.emit_with_suppressed(level, timestamp, args, 0);
    }

    fn emit_with_suppressed(
        &self,
        level: Level,
        timestamp: Timestamp,
        args: fmt::Arguments<'_>,
        suppressed: u64,
    ) {
        let mut buf = LineBuffer::new();
        if self
            .format_line(&mut buf, level, timestamp, args, suppressed)
            .is_ok()
        {
            self.sink.write_line(buf.as_bytes());
        }
    }

    fn format_line(
        &self,
        buf: &mut LineBuffer,
        level: Level,
        timestamp: Timestamp,
        args: fmt::Arguments<'_>,
        suppressed: u64,
    ) -> fmt::Result {
        use fmt::Write as _;

        if self.priority == PriorityPrefix::Journald {
            write!(buf, "{}", level.journald_prefix())?;
        }
        if timestamp == Timestamp::Local {
            self.write_timestamp(buf)?;
        }
        write!(buf, "{args}")?;
        if suppressed > 0 {
            write!(buf, " (suppressed {suppressed} earlier message(s))")?;
        }
        writeln!(buf)
    }

    fn write_timestamp(&self, buf: &mut LineBuffer) -> fmt::Result {
        use fmt::Write as _;

        let now_ms = self.clock.now_unix_millis();
        let unix_seconds = now_ms.div_euclid(1000);
        let millis_of_second = now_ms.rem_euclid(1000);
        let local = self.timezone.local(unix_seconds);
        write!(
            buf,
            "[{year}-{month:02}-{day:02} {hour:02}:{minute:02}:{second:02}.{millis_of_second:03} {abbreviation}] ",
            year = local.year,
            month = local.month,
            day = local.day,
            hour = local.hour,
            minute = local.minute,
            second = local.second,
            abbreviation = local.abbreviation,
        )
    }

    /// If `reason` is `Some`, [`Level::Debug`] is currently enabled, and
    /// this is the first time it has been reported for this `Logger`,
    /// emits one non-timestamped `debug!` line describing it. Below
    /// `Debug` it emits nothing and does not consume the once-only
    /// flag, so a later [`Logger::set_level`] can still report it. It is
    /// not a warning because glibc falls back to UTC silently, and
    /// oxide1090's stderr must not gain a line the C reference never
    /// prints. A separate, explicit `Option<&FallbackReason>`
    /// parameter (rather than re-reading `self.timezone` here) so the
    /// gating and wording are unit-testable without needing a real
    /// `TimeZone` that actually fell back -- `oxide1090-tz::TimeZone`
    /// only produces a non-`None` `fallback_reason()` through
    /// `TimeZone::from_env()`, which this crate must not call from a test
    /// (mutating `TZ` safely is not possible without `unsafe`, which is
    /// forbidden workspace-wide).
    fn maybe_note_fallback(&self, reason: Option<&FallbackReason>) {
        let Some(reason) = reason else {
            return;
        };
        if !self.level_enabled(Level::Debug) {
            return;
        }
        if self
            .noted_fallback
            .compare_exchange(false, true, Ordering::Relaxed, Ordering::Relaxed)
            .is_err()
        {
            return;
        }
        self.emit(
            Level::Debug,
            Timestamp::Plain,
            format_args!("oxide1090-log: local time zone unavailable, using UTC: {reason}"),
        );
    }
}

const fn severity_to_level(severity: u8) -> Level {
    match severity {
        0 => Level::Error,
        1 => Level::Warn,
        3 => Level::Debug,
        4 => Level::Trace,
        // `2` and any value a future refactor might otherwise produce
        // fall back to `Info`, the documented default -- never panics on
        // a value this module itself never stores.
        _ => Level::Info,
    }
}

#[cfg(test)]
mod tests {
    use super::{Logger, Timestamp};
    use crate::category::Category;
    use crate::level::Level;
    use crate::priority::PriorityPrefix;
    use crate::testing::{CaptureSink, FixedClock};
    use oxide1090_tz::{FallbackReason, TimeZone};

    fn fixed_timezone() -> TimeZone {
        TimeZone::from_posix_tz("CET-1CEST,M3.5.0,M10.5.0/3").expect("valid POSIX TZ string")
    }

    fn logger_at(level: Level, now_ms: i64) -> (Logger<CaptureSink, FixedClock>, CaptureSink) {
        logger_at_with_priority(level, now_ms, PriorityPrefix::Journald)
    }

    fn logger_at_with_priority(
        level: Level,
        now_ms: i64,
        priority: PriorityPrefix,
    ) -> (Logger<CaptureSink, FixedClock>, CaptureSink) {
        let sink = CaptureSink::new();
        let logger = Logger::new(
            sink.clone(),
            FixedClock::new(now_ms),
            fixed_timezone(),
            level,
            priority,
        );
        (logger, sink)
    }

    #[test]
    fn plain_messages_carry_only_the_journald_prefix() {
        let (logger, sink) = logger_at(Level::Info, 0);
        logger.log(Level::Info, Timestamp::Plain, format_args!("hello {}", 1));
        assert_eq!(sink.lines(), vec!["<6>hello 1".to_owned()]);
    }

    #[test]
    fn omit_priority_prints_no_prefix() {
        let (logger, sink) = logger_at_with_priority(Level::Info, 0, PriorityPrefix::Omit);
        logger.log(Level::Info, Timestamp::Plain, format_args!("hello {}", 1));
        assert_eq!(sink.lines(), vec!["hello 1".to_owned()]);
    }

    #[test]
    fn omit_priority_still_honours_the_timestamp_prefix() {
        let (logger, sink) =
            logger_at_with_priority(Level::Info, 1_679_792_400_123, PriorityPrefix::Omit);
        logger.log(Level::Info, Timestamp::Local, format_args!("hello"));
        assert_eq!(
            sink.lines(),
            vec!["[2023-03-26 03:00:00.123 CEST] hello".to_owned()]
        );
    }

    #[test]
    fn every_level_gets_its_documented_journald_prefix() {
        let (logger, sink) = logger_at(Level::Trace, 0);
        logger.log(Level::Error, Timestamp::Plain, format_args!("e"));
        logger.log(Level::Warn, Timestamp::Plain, format_args!("w"));
        logger.log(Level::Info, Timestamp::Plain, format_args!("i"));
        logger.log(Level::Debug, Timestamp::Plain, format_args!("d"));
        logger.log(Level::Trace, Timestamp::Plain, format_args!("t"));
        assert_eq!(
            sink.lines(),
            vec![
                "<3>e".to_owned(),
                "<4>w".to_owned(),
                "<6>i".to_owned(),
                "<7>d".to_owned(),
                "<7>t".to_owned(),
            ]
        );
    }

    #[test]
    fn timestamped_messages_match_printtimestamp_format() {
        // 2023-03-26T01:00:00Z + 2h (CEST, UTC+2) = 2023-03-26 03:00:00
        // local (spring forward instant for Europe/Berlin's rule; see
        // util.c's printTimestamp: "[%Y-%m-%d %T.mmm %Z] ").
        let (logger, sink) = logger_at(Level::Info, 1_679_792_400_123);
        logger.log(Level::Info, Timestamp::Local, format_args!("hello"));
        assert_eq!(
            sink.lines(),
            vec!["<6>[2023-03-26 03:00:00.123 CEST] hello".to_owned()]
        );
    }

    #[test]
    fn disabled_level_does_not_write_a_line() {
        let (logger, sink) = logger_at(Level::Error, 0);
        logger.log(Level::Info, Timestamp::Plain, format_args!("hidden"));
        assert_eq!(sink.lines(), Vec::<String>::new());
    }

    #[test]
    fn disabled_level_does_not_evaluate_format_arguments() {
        let (logger, sink) = logger_at(Level::Error, 0);
        let evaluated = std::cell::Cell::new(false);
        let side_effect = || {
            evaluated.set(true);
            "argument"
        };
        if logger.level_enabled(Level::Info) {
            logger.log(
                Level::Info,
                Timestamp::Plain,
                format_args!("{}", side_effect()),
            );
        }
        assert!(!evaluated.get());
        assert_eq!(sink.lines(), Vec::<String>::new());
    }

    #[test]
    fn category_debug_emits_regardless_of_level_once_enabled() {
        let (logger, sink) = logger_at(Level::Error, 0);
        logger.log_category(Category::Net, Timestamp::Plain, format_args!("net debug"));
        assert_eq!(
            sink.lines(),
            Vec::<String>::new(),
            "disabled category must not emit"
        );

        logger.enable_category(Category::Net);
        logger.log_category(Category::Net, Timestamp::Plain, format_args!("net debug"));
        assert_eq!(sink.lines(), vec!["<7>net debug".to_owned()]);
    }

    #[test]
    fn category_debug_only_emits_for_the_enabled_category() {
        let (logger, sink) = logger_at(Level::Error, 0);
        logger.enable_category(Category::Net);
        logger.log_category(Category::Cpr, Timestamp::Plain, format_args!("cpr debug"));
        assert_eq!(sink.lines(), Vec::<String>::new());
    }

    #[test]
    fn rate_limited_reports_suppressed_count_on_the_next_line() {
        use crate::rate_limit::RateLimited;

        let (logger, sink) = logger_at(Level::Warn, 0);
        let rate = RateLimited::new(1000);
        logger.log_rate_limited(Level::Warn, &rate, Timestamp::Plain, format_args!("flood"));
        logger.log_rate_limited(Level::Warn, &rate, Timestamp::Plain, format_args!("flood"));
        logger.log_rate_limited(Level::Warn, &rate, Timestamp::Plain, format_args!("flood"));
        assert_eq!(sink.lines(), vec!["<4>flood".to_owned()]);

        logger.clock.advance_to(1000);
        logger.log_rate_limited(Level::Warn, &rate, Timestamp::Plain, format_args!("flood"));
        assert_eq!(
            sink.lines(),
            vec![
                "<4>flood".to_owned(),
                "<4>flood (suppressed 2 earlier message(s))".to_owned(),
            ]
        );
    }

    #[test]
    fn rate_limited_respects_the_active_level() {
        use crate::rate_limit::RateLimited;

        let (logger, sink) = logger_at(Level::Error, 0);
        let rate = RateLimited::new(1000);
        logger.log_rate_limited(Level::Warn, &rate, Timestamp::Plain, format_args!("flood"));
        assert_eq!(sink.lines(), Vec::<String>::new());
    }

    #[test]
    fn fallback_note_fires_exactly_once_at_debug() {
        let (logger, sink) = logger_at(Level::Debug, 0);
        assert_eq!(sink.lines(), Vec::<String>::new());

        logger.maybe_note_fallback(Some(&FallbackReason::TzEmpty));
        logger.maybe_note_fallback(Some(&FallbackReason::TzEmpty));
        assert_eq!(sink.lines().len(), 1);
        assert!(sink.lines()[0].contains("TZ was empty"));
        assert!(sink.lines()[0].starts_with("<7>"));
    }

    #[test]
    fn fallback_note_also_appears_at_trace() {
        let (logger, sink) = logger_at(Level::Trace, 0);
        logger.maybe_note_fallback(Some(&FallbackReason::TzEmpty));
        assert_eq!(sink.lines().len(), 1);
    }

    #[test]
    fn fallback_note_is_silent_at_info_and_above() {
        for level in [Level::Error, Level::Warn, Level::Info] {
            let (logger, sink) = logger_at(level, 0);
            logger.maybe_note_fallback(Some(&FallbackReason::TzEmpty));
            assert_eq!(sink.lines(), Vec::<String>::new(), "level {level:?}");
        }
    }

    #[test]
    fn fallback_note_suppressed_below_debug_is_not_consumed() {
        let (logger, sink) = logger_at(Level::Info, 0);
        logger.maybe_note_fallback(Some(&FallbackReason::TzEmpty));
        assert_eq!(sink.lines(), Vec::<String>::new());

        logger.set_level(Level::Debug);
        logger.maybe_note_fallback(Some(&FallbackReason::TzEmpty));
        assert_eq!(sink.lines().len(), 1);
    }

    #[test]
    fn no_fallback_reason_never_notes() {
        let (logger, sink) = logger_at(Level::Debug, 0);
        logger.maybe_note_fallback(None);
        assert_eq!(sink.lines(), Vec::<String>::new());
    }

    #[test]
    fn construction_with_a_non_fallback_timezone_never_notes() {
        // `TimeZone::from_env()` is the only public way to produce a
        // `TimeZone` whose `fallback_reason()` is `Some`; reaching it
        // deterministically from a unit test would require mutating the
        // process's `TZ` environment variable, which needs `unsafe` in
        // the 2024 edition and is forbidden workspace-wide. `Logger::new`'s
        // call to `maybe_note_fallback` at construction is covered end to
        // end here for the common (non-fallback) case; the gating and
        // wording for an actual fallback are covered directly above.
        let (_logger, sink) = logger_at(Level::Info, 0);
        assert_eq!(sink.lines(), Vec::<String>::new());
    }
}
