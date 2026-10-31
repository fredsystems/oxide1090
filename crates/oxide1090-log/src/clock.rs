// Copyright (C) 2026 Fred Clausen
// SPDX-License-Identifier: GPL-3.0-or-later

//! The time source behind timestamped log lines and [`crate::RateLimited`],
//! injectable so tests are deterministic.

use std::time::{SystemTime, UNIX_EPOCH};

use oxide1090_conv::ValueInto;

/// A source of the current time, in whole milliseconds since the Unix
/// epoch.
///
/// [`SystemClock`] is the production implementation; tests inject
/// [`crate::testing::FixedClock`] instead, so timestamped output is
/// reproducible.
pub trait Clock: std::fmt::Debug + Send + Sync {
    /// The current time, in milliseconds since the Unix epoch (UTC).
    fn now_unix_millis(&self) -> i64;
}

/// The real wall clock, via [`SystemTime::now`].
#[derive(Debug, Clone, Copy, Default)]
pub struct SystemClock;

impl Clock for SystemClock {
    fn now_unix_millis(&self) -> i64 {
        let elapsed = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |duration| duration.as_millis());
        // `SystemTime::now()` is never before the epoch on a correctly
        // configured host; the fallback above (0) only matters if the
        // system clock is set before 1970. Saturate rather than panic if
        // milliseconds since the epoch somehow exceed `i64::MAX` (the
        // year 292,471,208,678).
        elapsed.value_into().unwrap_or(i64::MAX)
    }
}

#[cfg(test)]
mod tests {
    use super::{Clock, SystemClock};
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn system_clock_matches_system_time_within_a_generous_tolerance() {
        let expected = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("system clock after epoch")
            .as_millis();
        let actual = SystemClock.now_unix_millis();
        let expected: i64 = i64::try_from(expected).expect("fits in i64 today");
        assert!(
            (actual - expected).abs() < 5000,
            "actual={actual} expected={expected}"
        );
    }
}
