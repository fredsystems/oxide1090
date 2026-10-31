// Copyright (C) 2026 Fred Clausen
// SPDX-License-Identifier: GPL-3.0-or-later

//! The unleveled, never-prefixed stdout channel for byte-exact program
//! output.
//!
//! Covers help text, `--raw`, `--show-only`, and stats display. Separate
//! from the diagnostic log in [`crate::logger`]: stdout is a
//! compatibility surface, so nothing here adds a prefix, a level, or a
//! timestamp.

use std::fmt;
use std::io::{self, Write as _};
use std::sync::{Mutex, OnceLock, PoisonError};

use crate::buffer::LineBuffer;
use crate::stdio;

/// A buffered stdout-style channel.
///
/// `write` for raw bytes, `line` for one `fmt::Arguments` line (a
/// trailing `\n` is added), `flush` to push anything buffered out now.
/// Generic over the underlying writer so tests can inject an in-memory
/// buffer instead of the real stdout.
#[derive(Debug)]
pub struct OutChannel<W: io::Write + Send> {
    inner: Mutex<io::BufWriter<W>>,
}

impl<W: io::Write + Send> OutChannel<W> {
    /// Wraps `writer` in a buffered, lockable output channel.
    pub fn new(writer: W) -> Self {
        Self {
            inner: Mutex::new(io::BufWriter::new(writer)),
        }
    }

    /// Writes `bytes` as-is, with no added framing. Write errors are
    /// swallowed: this channel must never fail the program that asked for
    /// output.
    pub fn write(&self, bytes: &[u8]) {
        let mut writer = self.inner.lock().unwrap_or_else(PoisonError::into_inner);
        let _ = writer.write_all(bytes);
    }

    /// Writes one line built from `args`, with a trailing `\n` appended
    /// (formatted through the same stack-buffer-with-heap-spill adapter
    /// the diagnostic log uses, so a line under 1&nbsp;KiB never
    /// allocates).
    pub fn line(&self, args: fmt::Arguments<'_>) {
        use fmt::Write as _;

        let mut buf = LineBuffer::new();
        if buf.write_fmt(args).is_err() {
            return;
        }
        let mut writer = self.inner.lock().unwrap_or_else(PoisonError::into_inner);
        let _ = writer.write_all(buf.as_bytes());
        let _ = writer.write_all(b"\n");
    }

    /// Flushes any buffered output now.
    pub fn flush(&self) {
        let mut writer = self.inner.lock().unwrap_or_else(PoisonError::into_inner);
        let _ = writer.flush();
    }
}

fn global() -> &'static OutChannel<io::Stdout> {
    static GLOBAL: OnceLock<OutChannel<io::Stdout>> = OnceLock::new();
    GLOBAL.get_or_init(|| OutChannel::new(stdio::stdout()))
}

/// Writes `bytes` to the program's stdout channel, as-is.
pub fn write(bytes: &[u8]) {
    global().write(bytes);
}

/// Writes one line built from `args` to the program's stdout channel,
/// with a trailing `\n` appended.
pub fn line(args: fmt::Arguments<'_>) {
    global().line(args);
}

/// Flushes the program's stdout channel now.
pub fn flush() {
    global().flush();
}

#[cfg(test)]
mod tests {
    use super::OutChannel;
    use std::sync::{Arc, Mutex};

    #[derive(Debug, Clone, Default)]
    struct SharedBuffer(Arc<Mutex<Vec<u8>>>);

    impl std::io::Write for SharedBuffer {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            self.0
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .extend_from_slice(buf);
            Ok(buf.len())
        }

        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn write_emits_raw_bytes_with_no_framing() {
        let shared = SharedBuffer::default();
        let out = OutChannel::new(shared.clone());
        out.write(b"raw bytes, no newline");
        out.flush();
        assert_eq!(
            shared
                .0
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .as_slice(),
            b"raw bytes, no newline"
        );
    }

    #[test]
    fn line_appends_exactly_one_trailing_newline() {
        let shared = SharedBuffer::default();
        let out = OutChannel::new(shared.clone());
        out.line(format_args!("hello {}", "world"));
        out.flush();
        assert_eq!(
            shared
                .0
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .as_slice(),
            b"hello world\n"
        );
    }

    #[test]
    fn multiple_lines_accumulate_in_order() {
        let shared = SharedBuffer::default();
        let out = OutChannel::new(shared.clone());
        out.line(format_args!("first"));
        out.line(format_args!("second"));
        out.flush();
        assert_eq!(
            shared
                .0
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .as_slice(),
            b"first\nsecond\n"
        );
    }

    #[test]
    fn global_channel_functions_do_not_panic() {
        super::write(b"");
        super::line(format_args!("global channel smoke test"));
        super::flush();
    }
}
