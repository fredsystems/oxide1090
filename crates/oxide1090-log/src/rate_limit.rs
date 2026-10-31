// Copyright (C) 2026 Fred Clausen
// SPDX-License-Identifier: GPL-3.0-or-later

//! A call-site rate limiter for log lines that could otherwise flood the
//! log (mirrors the handful of readsb warnings that are rate-limited by
//! hand in the C reference), usable as a `static` thanks to a `const`
//! constructor.

use std::sync::{Mutex, PoisonError};

/// Gates how often the line at one call site is actually emitted.
///
/// Construct one as a `static` at the call site with [`RateLimited::new`]
/// and pass it to [`crate::warn_rl`] (or [`crate::Logger::log_rate_limited`]
/// directly). Messages suppressed during the interval are counted and
/// reported in the wording of the next line that is actually emitted: see
/// [`RateLimited::gate`].
#[derive(Debug)]
pub struct RateLimited {
    interval_ms: i64,
    state: Mutex<State>,
}

#[derive(Debug)]
struct State {
    /// The clock time the last emitted line was logged at, or `None` if
    /// no line has been emitted yet (the first call always emits).
    last_emit_ms: Option<i64>,
    /// How many calls have been suppressed since the last emitted line.
    suppressed: u64,
}

impl RateLimited {
    /// Creates a rate limiter that emits at most once per `interval_ms`
    /// milliseconds. `const` so this can be a call-site `static`.
    #[must_use]
    pub const fn new(interval_ms: i64) -> Self {
        Self {
            interval_ms,
            state: Mutex::new(State {
                last_emit_ms: None,
                suppressed: 0,
            }),
        }
    }

    /// Decides whether a call at `now_ms` should emit.
    ///
    /// Returns `Some(suppressed)` -- the number of calls suppressed since
    /// the last emitted line, usually folded into that line's wording --
    /// when this call should emit (and resets the suppressed counter to
    /// zero as a side effect). Returns `None`, after incrementing the
    /// suppressed counter, when this call should be suppressed.
    pub(crate) fn gate(&self, now_ms: i64) -> Option<u64> {
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        let should_emit = state
            .last_emit_ms
            .is_none_or(|last| now_ms.saturating_sub(last) >= self.interval_ms);

        if should_emit {
            let suppressed = state.suppressed;
            state.suppressed = 0;
            state.last_emit_ms = Some(now_ms);
            Some(suppressed)
        } else {
            state.suppressed = state.suppressed.saturating_add(1);
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::RateLimited;

    #[test]
    fn first_call_always_emits_with_zero_suppressed() {
        let rate = RateLimited::new(1000);
        assert_eq!(rate.gate(0), Some(0));
    }

    #[test]
    fn calls_within_the_interval_are_suppressed_and_counted() {
        let rate = RateLimited::new(1000);
        assert_eq!(rate.gate(0), Some(0));
        assert_eq!(rate.gate(100), None);
        assert_eq!(rate.gate(500), None);
        assert_eq!(rate.gate(999), None);
        // Emits again once the interval has elapsed, reporting the three
        // suppressed calls above.
        assert_eq!(rate.gate(1000), Some(3));
        // The counter resets after an emission.
        assert_eq!(rate.gate(1001), None);
        assert_eq!(rate.gate(2000), Some(1));
    }

    #[test]
    fn usable_as_a_static_const_item() {
        static RATE: RateLimited = RateLimited::new(5000);
        assert_eq!(RATE.gate(0), Some(0));
    }
}
