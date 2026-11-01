// Copyright (C) 2026 Fred Clausen
// SPDX-License-Identifier: GPL-3.0-or-later

//! The unleveled, never-prefixed stdout and stderr channels for
//! byte-exact program output.
//!
//! The stdout channel ([`write`], [`line`], [`flush`]) covers help text,
//! `--raw`, `--show-only`, and stats display. It is buffered
//! ([`OutChannel`]), like C's stdout. The stderr channel
//! ([`err_write`], [`err_line`], [`err_flush`]) covers multi-line output
//! that belongs on stderr instead, such as usage text printed on a CLI
//! error (mirroring readsb's usage-on-error output). Both are separate
//! from the diagnostic log in [`crate::logger`]: this is a compatibility
//! surface, so nothing here adds a prefix, a level, or a timestamp.
//!
//! The stderr channel is write-through ([`ErrChannel`]), not buffered:
//! C's stderr is unbuffered, and diagnostic log lines are written to
//! stderr directly. A buffered stderr channel would hold bytes back while
//! a later log line went straight out, reordering the two relative to
//! program order. Each [`ErrChannel::write`] and [`ErrChannel::line`]
//! call is one `write_all` on the underlying writer, under the channel's
//! lock.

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

/// An unbuffered, write-through stderr-style channel.
///
/// Same method set as [`OutChannel`], but every `write` and `line` call
/// goes straight to the underlying writer under the channel's lock, with
/// no intermediate buffer, so the bytes are visible immediately and keep
/// their program order relative to other direct stderr writers such as
/// the diagnostic log. A `line` is formatted first (with its trailing
/// `\n`) and then issued as a single `write_all`, so it is one write
/// call, never a line followed by a separate newline write.
#[derive(Debug)]
pub struct ErrChannel<W: io::Write + Send> {
    inner: Mutex<W>,
}

impl<W: io::Write + Send> ErrChannel<W> {
    /// Wraps `writer` in an unbuffered, lockable output channel.
    pub const fn new(writer: W) -> Self {
        Self {
            inner: Mutex::new(writer),
        }
    }

    /// Writes `bytes` as-is, with no added framing, straight to the
    /// underlying writer. Write errors are swallowed: this channel must
    /// never fail the program that asked for output.
    pub fn write(&self, bytes: &[u8]) {
        let mut writer = self.inner.lock().unwrap_or_else(PoisonError::into_inner);
        let _ = writer.write_all(bytes);
    }

    /// Writes one line built from `args`, with a trailing `\n` appended,
    /// as a single `write_all` on the underlying writer (formatted
    /// through the same stack-buffer-with-heap-spill adapter the
    /// diagnostic log uses, so a line under 1&nbsp;KiB never allocates).
    pub fn line(&self, args: fmt::Arguments<'_>) {
        use fmt::Write as _;

        let mut buf = LineBuffer::new();
        if buf.write_fmt(args).is_err() || buf.write_char('\n').is_err() {
            return;
        }
        let mut writer = self.inner.lock().unwrap_or_else(PoisonError::into_inner);
        let _ = writer.write_all(buf.as_bytes());
    }

    /// Calls the underlying writer's `flush`. Nothing is buffered here,
    /// so this only matters if the underlying writer buffers itself.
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

fn global_err() -> &'static ErrChannel<io::Stderr> {
    static GLOBAL: OnceLock<ErrChannel<io::Stderr>> = OnceLock::new();
    GLOBAL.get_or_init(|| ErrChannel::new(stdio::stderr()))
}

/// Writes `bytes` to the program's unleveled stderr channel, as-is.
pub fn err_write(bytes: &[u8]) {
    global_err().write(bytes);
}

/// Writes one line built from `args` to the program's unleveled stderr
/// channel, with a trailing `\n` appended.
pub fn err_line(args: fmt::Arguments<'_>) {
    global_err().line(args);
}

/// Flushes the program's unleveled stderr channel.
///
/// The channel is write-through, so every earlier [`err_write`] /
/// [`err_line`] has already reached stderr and this is effectively a
/// no-op, kept for API stability.
pub fn err_flush() {
    global_err().flush();
}

#[cfg(test)]
mod tests {
    use super::{ErrChannel, OutChannel};
    use crate::level::Level;
    use crate::logger::{Logger, Timestamp};
    use crate::priority::PriorityPrefix;
    use crate::sink::Sink;
    use crate::testing::FixedClock;
    use oxide1090_tz::TimeZone;
    use std::sync::{Arc, Mutex, PoisonError};

    /// Records every write call as its own chunk, and doubles as a
    /// [`Sink`] so a channel and a `Logger` can share one recorder.
    #[derive(Debug, Clone, Default)]
    struct ChunkRecorder(Arc<Mutex<Vec<Vec<u8>>>>);

    impl ChunkRecorder {
        fn chunks(&self) -> Vec<Vec<u8>> {
            self.0
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .clone()
        }
    }

    impl std::io::Write for ChunkRecorder {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            self.0
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .push(buf.to_vec());
            Ok(buf.len())
        }

        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    impl Sink for ChunkRecorder {
        fn write_line(&self, line: &[u8]) {
            self.0
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .push(line.to_vec());
        }
    }

    #[derive(Debug, Clone, Default)]
    struct SharedBuffer(Arc<Mutex<Vec<u8>>>);

    impl std::io::Write for SharedBuffer {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            self.0
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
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
                .unwrap_or_else(PoisonError::into_inner)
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
                .unwrap_or_else(PoisonError::into_inner)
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
                .unwrap_or_else(PoisonError::into_inner)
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

    #[test]
    fn err_channel_writes_raw_bytes_with_no_framing() {
        let shared = SharedBuffer::default();
        let out = ErrChannel::new(shared.clone());
        out.write(b"raw stderr bytes, no newline");
        out.flush();
        assert_eq!(
            shared
                .0
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .as_slice(),
            b"raw stderr bytes, no newline"
        );
    }

    #[test]
    fn global_err_channel_functions_do_not_panic() {
        super::err_write(b"");
        super::err_line(format_args!("global stderr channel smoke test"));
        super::err_flush();
    }

    #[test]
    fn err_channel_bytes_are_visible_immediately_without_flush() {
        let shared = SharedBuffer::default();
        let out = ErrChannel::new(shared.clone());
        out.write(b"raw");
        assert_eq!(
            shared
                .0
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .as_slice(),
            b"raw"
        );
        out.line(format_args!("usage: {}", "readsb"));
        assert_eq!(
            shared
                .0
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .as_slice(),
            b"rawusage: readsb\n"
        );
    }

    #[test]
    fn out_channel_still_buffers_until_flushed() {
        let shared = SharedBuffer::default();
        let out = OutChannel::new(shared.clone());
        out.line(format_args!("held back"));
        assert!(
            shared
                .0
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .is_empty()
        );
        out.flush();
        assert_eq!(
            shared
                .0
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .as_slice(),
            b"held back\n"
        );
    }

    #[test]
    fn err_channel_line_is_exactly_one_write_call() {
        let recorder = ChunkRecorder::default();
        let out = ErrChannel::new(recorder.clone());
        out.line(format_args!("one {}", "line"));
        assert_eq!(recorder.chunks(), vec![b"one line\n".to_vec()]);
    }

    #[test]
    fn err_channel_line_that_spills_to_the_heap_is_still_one_write_call() {
        let recorder = ChunkRecorder::default();
        let out = ErrChannel::new(recorder.clone());
        let long = "x".repeat(4096);
        out.line(format_args!("{long}"));
        assert_eq!(recorder.chunks(), vec![format!("{long}\n").into_bytes()]);
    }

    #[test]
    fn err_channel_write_is_one_write_call_per_call() {
        let recorder = ChunkRecorder::default();
        let out = ErrChannel::new(recorder.clone());
        out.write(b"ab");
        out.write(b"cd");
        assert_eq!(recorder.chunks(), vec![b"ab".to_vec(), b"cd".to_vec()]);
    }

    #[test]
    fn err_channel_and_logger_sharing_a_recorder_keep_program_order() {
        let recorder = ChunkRecorder::default();
        let channel = ErrChannel::new(recorder.clone());
        let logger = Logger::new(
            recorder.clone(),
            FixedClock::new(0),
            TimeZone::from_posix_tz("UTC0").expect("valid POSIX TZ string"),
            Level::Info,
            PriorityPrefix::Omit,
        );

        channel.line(format_args!("usage line 1"));
        logger.log(Level::Info, Timestamp::Plain, format_args!("log line A"));
        channel.write(b"usage line 2\n");
        logger.log(Level::Info, Timestamp::Plain, format_args!("log line B"));
        channel.line(format_args!("usage line 3"));

        assert_eq!(
            recorder.chunks(),
            vec![
                b"usage line 1\n".to_vec(),
                b"log line A\n".to_vec(),
                b"usage line 2\n".to_vec(),
                b"log line B\n".to_vec(),
                b"usage line 3\n".to_vec(),
            ]
        );
    }
}
