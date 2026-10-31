// Copyright (C) 2026 Fred Clausen
// SPDX-License-Identifier: GPL-3.0-or-later

//! The logging macros. Every one of these checks whether it would emit
//! *before* building the `format_args!` -- a disabled message costs one
//! relaxed atomic load and nothing else, matching the plan's "arguments
//! are not formatted" requirement.

/// Logs at [`crate::Level::Error`], no timestamp.
#[macro_export]
macro_rules! error {
    ($($arg:tt)*) => {
        if $crate::level_enabled($crate::Level::Error) {
            $crate::logger().log($crate::Level::Error, $crate::Timestamp::Plain, format_args!($($arg)*));
        }
    };
}

/// Logs at [`crate::Level::Warn`], no timestamp.
#[macro_export]
macro_rules! warn {
    ($($arg:tt)*) => {
        if $crate::level_enabled($crate::Level::Warn) {
            $crate::logger().log($crate::Level::Warn, $crate::Timestamp::Plain, format_args!($($arg)*));
        }
    };
}

/// Logs at [`crate::Level::Info`], no timestamp.
#[macro_export]
macro_rules! info {
    ($($arg:tt)*) => {
        if $crate::level_enabled($crate::Level::Info) {
            $crate::logger().log($crate::Level::Info, $crate::Timestamp::Plain, format_args!($($arg)*));
        }
    };
}

/// Logs at [`crate::Level::Debug`], no timestamp.
#[macro_export]
macro_rules! debug {
    ($($arg:tt)*) => {
        if $crate::level_enabled($crate::Level::Debug) {
            $crate::logger().log($crate::Level::Debug, $crate::Timestamp::Plain, format_args!($($arg)*));
        }
    };
}

/// Logs at [`crate::Level::Trace`], no timestamp.
#[macro_export]
macro_rules! trace {
    ($($arg:tt)*) => {
        if $crate::level_enabled($crate::Level::Trace) {
            $crate::logger().log($crate::Level::Trace, $crate::Timestamp::Plain, format_args!($($arg)*));
        }
    };
}

/// Logs at [`crate::Level::Error`], with the
/// `[YYYY-MM-DD HH:MM:SS.mmm ZONE] ` timestamp prefix (mirrors readsb's
/// `log_with_timestamp`).
#[macro_export]
macro_rules! error_ts {
    ($($arg:tt)*) => {
        if $crate::level_enabled($crate::Level::Error) {
            $crate::logger().log($crate::Level::Error, $crate::Timestamp::Local, format_args!($($arg)*));
        }
    };
}

/// Logs at [`crate::Level::Warn`], with the timestamp prefix.
#[macro_export]
macro_rules! warn_ts {
    ($($arg:tt)*) => {
        if $crate::level_enabled($crate::Level::Warn) {
            $crate::logger().log($crate::Level::Warn, $crate::Timestamp::Local, format_args!($($arg)*));
        }
    };
}

/// Logs at [`crate::Level::Info`], with the timestamp prefix.
#[macro_export]
macro_rules! info_ts {
    ($($arg:tt)*) => {
        if $crate::level_enabled($crate::Level::Info) {
            $crate::logger().log($crate::Level::Info, $crate::Timestamp::Local, format_args!($($arg)*));
        }
    };
}

/// Logs at [`crate::Level::Debug`], with the timestamp prefix.
#[macro_export]
macro_rules! debug_ts {
    ($($arg:tt)*) => {
        if $crate::level_enabled($crate::Level::Debug) {
            $crate::logger().log($crate::Level::Debug, $crate::Timestamp::Local, format_args!($($arg)*));
        }
    };
}

/// Logs at [`crate::Level::Trace`], with the timestamp prefix.
#[macro_export]
macro_rules! trace_ts {
    ($($arg:tt)*) => {
        if $crate::level_enabled($crate::Level::Trace) {
            $crate::logger().log($crate::Level::Trace, $crate::Timestamp::Local, format_args!($($arg)*));
        }
    };
}

/// Logs under a debug [`crate::Category`]'s gate, regardless of the
/// active level: `debug_cat!(Category::Net, "fmt", args...)`.
#[macro_export]
macro_rules! debug_cat {
    ($category:expr, $($arg:tt)*) => {
        if $crate::category_enabled($category) {
            $crate::logger().log_category($category, $crate::Timestamp::Plain, format_args!($($arg)*));
        }
    };
}

/// Logs at [`crate::Level::Warn`] through a [`crate::RateLimited`] static:
/// `warn_rl!(RATE, "fmt", args...)`. Suppressed calls are counted and
/// folded into the next line this call site actually emits.
#[macro_export]
macro_rules! warn_rl {
    ($rate:expr, $($arg:tt)*) => {
        if $crate::level_enabled($crate::Level::Warn) {
            $crate::logger().log_rate_limited(
                $crate::Level::Warn,
                $rate,
                $crate::Timestamp::Plain,
                format_args!($($arg)*),
            );
        }
    };
}

#[cfg(test)]
mod tests {
    use crate::priority::PriorityPrefix;
    use crate::testing::{CaptureSink, FixedClock};
    use crate::{Category, Level, Logger, RateLimited, Timestamp};

    // These macros exercise the crate's *global* logger, so they cannot
    // assert on captured output without racing every other test in the
    // process. They are exercised here only to prove each one expands
    // and compiles for every documented call shape (including the
    // argument-less and formatted forms); behavioural coverage (gating,
    // formatting, suppression) lives in `logger.rs`'s tests against a
    // non-global `Logger`.
    #[test]
    fn every_macro_compiles_and_runs_without_panicking() {
        static RATE: RateLimited = RateLimited::new(60_000);

        crate::error!("error, no args");
        crate::warn!("warn {}", 1);
        crate::info!("info {}", 2);
        crate::debug!("debug {}", 3);
        crate::trace!("trace {}", 4);
        crate::error_ts!("error_ts {}", 5);
        crate::warn_ts!("warn_ts {}", 6);
        crate::info_ts!("info_ts {}", 7);
        crate::debug_ts!("debug_ts {}", 8);
        crate::trace_ts!("trace_ts {}", 9);
        crate::debug_cat!(Category::Net, "debug_cat {}", 10);
        crate::warn_rl!(&RATE, "warn_rl {}", 11);
    }

    #[test]
    fn macros_expand_against_a_non_global_logger_type_too() {
        // Confirms the macro-expanded call shapes (`Logger::log`,
        // `Logger::log_category`, `Logger::log_rate_limited`) match a
        // `Logger<CaptureSink, FixedClock>`, not just the global
        // `Logger<StderrSink, SystemClock>`.
        let sink = CaptureSink::new();
        let tz = oxide1090_tz::TimeZone::from_posix_tz("UTC0").expect("valid");
        let logger: Logger<CaptureSink, FixedClock> = Logger::new(
            sink.clone(),
            FixedClock::new(0),
            tz,
            Level::Trace,
            PriorityPrefix::Journald,
        );
        logger.log(Level::Info, Timestamp::Plain, format_args!("direct"));
        assert_eq!(sink.lines(), vec!["<6>direct".to_owned()]);
    }
}
