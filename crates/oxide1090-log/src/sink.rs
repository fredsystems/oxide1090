// Copyright (C) 2026 Fred Clausen
// SPDX-License-Identifier: GPL-3.0-or-later

//! Where a formatted diagnostic log line goes.

use std::io::Write as _;
use std::sync::{Mutex, PoisonError};

use crate::stdio;

/// A destination for whole, already-formatted diagnostic log lines
/// (including the trailing newline).
///
/// [`write_line`](Sink::write_line) must write `line` as one atomic unit
/// so concurrent writers never interleave within a line; implementations
/// achieve this with a lock around a single `write_all` call.
/// [`StderrSink`] is the production destination;
/// [`crate::testing::CaptureSink`] captures lines in memory for tests.
pub trait Sink: std::fmt::Debug + Send + Sync {
    /// Writes `line` (already newline-terminated) as a single atomic
    /// unit. Write errors are swallowed: logging must never fail the
    /// program that asked for it.
    fn write_line(&self, line: &[u8]);
}

/// Writes every line to the process's stderr, one `write_all` call per
/// line under a lock, so lines from different threads are never
/// interleaved.
#[derive(Debug, Default)]
pub struct StderrSink {
    lock: Mutex<()>,
}

impl Sink for StderrSink {
    fn write_line(&self, line: &[u8]) {
        let _guard = self.lock.lock().unwrap_or_else(PoisonError::into_inner);
        let _ = stdio::stderr().write_all(line);
    }
}

#[cfg(test)]
mod tests {
    use super::{Sink, StderrSink};

    #[test]
    fn stderr_sink_swallows_nothing_panics_on_write() {
        // There is no portable way to assert on stderr's bytes from a
        // unit test without capturing the fd; this exercises the write
        // path for panics only. Line formatting and content are tested
        // against `crate::testing::CaptureSink` instead.
        let sink = StderrSink::default();
        sink.write_line(b"<6>hello\n");
    }
}
