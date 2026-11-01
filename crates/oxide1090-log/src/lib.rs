// Copyright (C) 2026 Fred Clausen
// SPDX-License-Identifier: GPL-3.0-or-later

//! The workspace's only output path (`Documents/MASTER_PLAN.md`, "Output
//! and logging"): a leveled, category-gated diagnostic log on stderr, and
//! a separate, unleveled, byte-exact stdout channel ([`out`]). No other
//! crate may call `println!` / `eprintln!` / `print!` / `eprint!`.
//!
//! # Diagnostic log (stderr)
//!
//! Five [`Level`]s (`Error` down to `Trace`), selected once at startup by
//! [`init`] / [`init_from_env`] (the `OXIDE1090_LOG` environment
//! variable; there is no CLI flag). Every line carries a journald `<N>`
//! priority prefix when stderr is connected to the systemd journal (see
//! [`PriorityPrefix`]), and no prefix at all on a terminal, file, or
//! pipe -- as readsb prints it. Call the `_ts` macro variants for
//! readsb's `log_with_timestamp` `[YYYY-MM-DD HH:MM:SS.mmm ZONE] ` prefix
//! instead (local time, via `oxide1090-tz`).
//!
//! ```
//! oxide1090_log::init(oxide1090_log::Level::Debug);
//! oxide1090_log::info!("decoder starting, {} clients configured", 3);
//! oxide1090_log::warn_ts!("no GPS fix after {}s", 30);
//! ```
//!
//! [`Category`] mirrors readsb's `--debug` letters: [`debug_cat`] emits
//! regardless of the active [`Level`] once its category is enabled via
//! [`enable_category`].
//!
//! ```
//! use oxide1090_log::Category;
//!
//! oxide1090_log::enable_category(Category::Net);
//! oxide1090_log::debug_cat!(Category::Net, "connecting to {}:{}", "localhost", 30005);
//! ```
//!
//! [`RateLimited`] gates a noisy call site to at most once per interval,
//! via [`warn_rl`]:
//!
//! ```
//! use oxide1090_log::RateLimited;
//!
//! static TOO_MANY_CLIENTS: RateLimited = RateLimited::new(60_000);
//! oxide1090_log::warn_rl!(&TOO_MANY_CLIENTS, "rejected a connection: too many clients");
//! ```
//!
//! A disabled macro call costs one relaxed atomic load; its arguments are
//! never formatted.
//!
//! # Program output (stdout and stderr)
//!
//! [`out::write`], [`out::line`], and [`out::flush`] write to a separate,
//! buffered ([`out::OutChannel`]), never-prefixed stdout channel for
//! byte-exact program output (help text, `--raw`, `--show-only`, stats
//! display).
//! [`out::err_write`], [`out::err_line`], and [`out::err_flush`] are the
//! equivalent, unleveled channel for stderr, for multi-line output that
//! belongs there instead (usage text printed on a CLI error, mirroring
//! readsb's usage-on-error output). The stderr channel is write-through
//! ([`out::ErrChannel`]), like C's unbuffered stderr, so it keeps program
//! order relative to the diagnostic log, which also writes to stderr
//! directly; [`out::err_flush`] is effectively a no-op kept for API
//! stability.
//!
//! # Testing against this crate
//!
//! [`Logger`] is the non-global type every macro routes through via one
//! shared global instance; construct one directly (with
//! [`testing::CaptureSink`] and [`testing::FixedClock`]) to assert on
//! formatted output deterministically, without racing other tests on
//! global state.

mod buffer;
mod category;
mod clock;
mod level;
mod logger;
mod macros;
mod priority;
mod rate_limit;
mod sink;
mod stdio;

pub mod out;
pub mod testing;

use std::env;
use std::sync::OnceLock;

pub use category::Category;
pub use clock::{Clock, SystemClock};
pub use level::Level;
pub use logger::{Logger, Timestamp};
pub use priority::PriorityPrefix;
pub use rate_limit::RateLimited;
pub use sink::{Sink, StderrSink};

/// The `OXIDE1090_LOG` environment variable name (`error`, `warn`,
/// `info`, `debug`, or `trace`, case-insensitive; default `info`).
const LEVEL_ENV_VAR: &str = "OXIDE1090_LOG";

/// The concrete type of the process-wide [`Logger`] every macro in this
/// crate routes through.
type GlobalLogger = Logger<StderrSink, SystemClock>;

/// The process-wide [`Logger`], resolved (including the time zone, via
/// [`oxide1090_tz::TimeZone::from_env`]) on first use and reused for the
/// rest of the process's life.
#[must_use]
pub fn logger() -> &'static GlobalLogger {
    static GLOBAL: OnceLock<GlobalLogger> = OnceLock::new();
    GLOBAL.get_or_init(|| {
        Logger::new(
            StderrSink::default(),
            SystemClock,
            oxide1090_tz::TimeZone::from_env(),
            Level::Info,
            priority::detect_at_startup(),
        )
    })
}

/// Whether a message at `level` would be emitted by the global
/// [`logger`] right now. Used by every logging macro to skip formatting
/// arguments when the answer is `false`.
#[must_use]
pub fn level_enabled(level: Level) -> bool {
    logger().level_enabled(level)
}

/// Whether `category` is enabled on the global [`logger`] right now.
#[must_use]
pub fn category_enabled(category: Category) -> bool {
    logger().category_enabled(category)
}

/// Sets the global [`logger`]'s level directly.
///
/// Overrides whatever [`init_from_env`] would have chosen. A program
/// calls this (or [`init_from_env`]) once at startup, before logging
/// anything it cares about gating correctly -- there is no CLI flag for
/// the log level (see `Documents/MASTER_PLAN.md`, "Output and logging").
pub fn init(level: Level) {
    logger().set_level(level);
}

/// Sets the global [`logger`]'s level from the `OXIDE1090_LOG`
/// environment variable.
///
/// Case-insensitive `error` / `warn` / `info` / `debug` / `trace`. Unset:
/// level stays at the default, [`Level::Info`]. Set but invalid: falls
/// back to [`Level::Info`] and emits one `warn!` line naming the bad
/// value.
pub fn init_from_env() {
    match env::var(LEVEL_ENV_VAR) {
        Err(env::VarError::NotPresent) => {}
        Err(env::VarError::NotUnicode(_)) => {
            logger().set_level(Level::Info);
            warn!("{LEVEL_ENV_VAR} is not valid Unicode; using info");
        }
        Ok(value) => {
            if let Some(level) = Level::parse(&value) {
                logger().set_level(level);
            } else {
                logger().set_level(Level::Info);
                warn!(
                    "{LEVEL_ENV_VAR}={value:?} is not a valid log level (error|warn|info|debug|trace); using info"
                );
            }
        }
    }
}

/// Enables one debug [`Category`] on the global [`logger`], in addition
/// to any already enabled.
pub fn enable_category(category: Category) {
    logger().enable_category(category);
}

#[cfg(test)]
mod tests {
    use super::{LEVEL_ENV_VAR, Level};

    #[test]
    fn env_var_name_matches_the_documented_name() {
        assert_eq!(LEVEL_ENV_VAR, "OXIDE1090_LOG");
    }

    #[test]
    fn level_enabled_and_logger_agree() {
        let previous = super::logger().level();
        super::init(Level::Error);
        assert!(super::level_enabled(Level::Error));
        assert!(!super::level_enabled(Level::Info));
        super::init(previous);
    }

    #[test]
    fn category_enabled_reports_what_enable_category_set() {
        use crate::Category;

        super::enable_category(Category::Garbage);
        assert!(super::category_enabled(Category::Garbage));
    }

    #[test]
    fn init_sets_the_global_level() {
        let previous = super::logger().level();
        super::init(Level::Trace);
        assert_eq!(super::logger().level(), Level::Trace);
        super::init(previous);
    }
}
