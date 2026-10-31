// Copyright (C) 2026 Fred Clausen
// SPDX-License-Identifier: GPL-3.0-or-later

//! Deterministic [`crate::Clock`] and [`crate::Sink`] implementations for
//! this crate's own tests, and for any other crate that wants to assert
//! on `oxide1090-log` output without touching stderr or the wall clock.

use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use crate::clock::Clock;
use crate::sink::Sink;

/// A [`Clock`] that always reports a value set by the test, advanced
/// explicitly with [`FixedClock::advance_to`].
#[derive(Debug)]
pub struct FixedClock {
    millis: AtomicI64,
}

impl FixedClock {
    /// Creates a clock fixed at `millis` (milliseconds since the Unix
    /// epoch).
    #[must_use]
    pub const fn new(millis: i64) -> Self {
        Self {
            millis: AtomicI64::new(millis),
        }
    }

    /// Advances the clock to `millis`.
    pub fn advance_to(&self, millis: i64) {
        self.millis.store(millis, Ordering::Relaxed);
    }
}

impl Clock for FixedClock {
    fn now_unix_millis(&self) -> i64 {
        self.millis.load(Ordering::Relaxed)
    }
}

/// A [`Sink`] that captures every line in memory, for assertions in tests.
///
/// Cheap to [`Clone`]: clones share the same captured lines (an `Arc`), so
/// a test can hand a `Logger` one clone and keep another to read back what
/// was written.
#[derive(Debug, Default, Clone)]
pub struct CaptureSink {
    lines: Arc<Mutex<Vec<Vec<u8>>>>,
}

impl CaptureSink {
    /// Creates an empty capture sink.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Every captured line so far, UTF-8 decoded (lossily) with the
    /// trailing newline stripped, in the order they were written.
    #[must_use]
    pub fn lines(&self) -> Vec<String> {
        self.lines
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .iter()
            .map(|line| {
                String::from_utf8_lossy(line)
                    .trim_end_matches('\n')
                    .to_owned()
            })
            .collect()
    }
}

impl Sink for CaptureSink {
    fn write_line(&self, line: &[u8]) {
        self.lines
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(line.to_vec());
    }
}

#[cfg(test)]
mod tests {
    use super::{CaptureSink, FixedClock};
    use crate::clock::Clock;
    use crate::sink::Sink;

    #[test]
    fn fixed_clock_reports_the_configured_value_until_advanced() {
        let clock = FixedClock::new(42);
        assert_eq!(clock.now_unix_millis(), 42);
        clock.advance_to(100);
        assert_eq!(clock.now_unix_millis(), 100);
    }

    #[test]
    fn capture_sink_records_lines_in_order() {
        let sink = CaptureSink::new();
        sink.write_line(b"first\n");
        sink.write_line(b"second\n");
        assert_eq!(sink.lines(), vec!["first".to_owned(), "second".to_owned()]);
    }

    #[test]
    fn capture_sink_clones_share_captured_lines() {
        let sink = CaptureSink::new();
        let handle = sink.clone();
        handle.write_line(b"shared\n");
        assert_eq!(sink.lines(), vec!["shared".to_owned()]);
    }
}
