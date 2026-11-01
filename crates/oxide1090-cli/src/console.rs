// Copyright (C) 2026 Fred Clausen
// SPDX-License-Identifier: GPL-3.0-or-later

//! Where the command-line parser writes: the byte-exact stdout and stderr
//! channels and the one timestamped log line.
//!
//! The parser never touches a process stream. The production
//! implementation of [`Console`] lives in the binary and routes to
//! `oxide1090-log`; tests use [`BufferConsole`] and inspect the bytes.

/// The output surface of the command-line parser.
pub trait Console {
    /// Writes `bytes` to the stdout channel (`--help`, `--usage`).
    fn out(&mut self, bytes: &[u8]);

    /// Writes `bytes` to the unleveled stderr channel, unmodified. Every
    /// diagnostic readsb prints with `fprintf(stderr, ...)` goes here.
    fn err(&mut self, bytes: &[u8]);

    /// Logs `message` as one stderr line prefixed with the local-time
    /// stamp `log_with_timestamp` writes (`[YYYY-MM-DD HH:MM:SS.mmm ZONE] `).
    /// `message` carries no trailing newline.
    fn log_timestamped(&mut self, message: &str);
}

/// A [`Console`] that records what is written, for tests.
///
/// [`Console::log_timestamped`] appends `[<timestamp>] <message>\n` to
/// [`BufferConsole::err`]: the text `oxide1090-difftest`'s `LogTimestamps`
/// normaliser leaves in place of a real timestamp.
#[derive(Debug, Default)]
pub struct BufferConsole {
    /// Every byte written through [`Console::out`].
    pub out: Vec<u8>,
    /// Every byte written through [`Console::err`] and
    /// [`Console::log_timestamped`].
    pub err: Vec<u8>,
}

impl Console for BufferConsole {
    fn out(&mut self, bytes: &[u8]) {
        self.out.extend_from_slice(bytes);
    }

    fn err(&mut self, bytes: &[u8]) {
        self.err.extend_from_slice(bytes);
    }

    fn log_timestamped(&mut self, message: &str) {
        self.err.extend_from_slice(b"[<timestamp>] ");
        self.err.extend_from_slice(message.as_bytes());
        self.err.push(b'\n');
    }
}

#[cfg(test)]
mod tests {
    use super::{BufferConsole, Console};

    #[test]
    fn buffer_console_records_each_channel_separately() {
        let mut console = BufferConsole::default();
        console.out(b"a");
        console.err(b"b");
        console.out(b"c");
        assert_eq!(console.out, b"ac");
        assert_eq!(console.err, b"b");
    }

    #[test]
    fn log_timestamped_renders_the_normalised_stamp_and_a_newline() {
        let mut console = BufferConsole::default();
        console.err(b"x\n");
        console.log_timestamped("readsb starting up.");
        assert_eq!(console.err, b"x\n[<timestamp>] readsb starting up.\n");
        assert_eq!(console.out, b"");
    }
}
