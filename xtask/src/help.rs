// Copyright (C) 2026 Fred Clausen
// SPDX-License-Identifier: GPL-3.0-or-later

//! Builds and writes usage text.
//!
//! Usage text is program output (the compatibility surface documented in
//! `oxide1090-log`'s `out` module), not a diagnostic -- so it goes out
//! through the stdout or stderr channel, never through the leveled logger.
//! `--help` / `-h` / `help` write it to stdout and exit `0`; no arguments,
//! an unknown subcommand, or extra arguments after a recognised one write
//! it to stderr (after one `error!` line naming the problem) and exit `2`,
//! mirroring readsb's usage-on-error output. Writing is generic over a
//! small [`Channel`] trait so a test can assert the text reaches the
//! stdout/stderr channel abstraction (an in-memory [`OutChannel`]) without
//! touching the real process stdout/stderr; `oxide1090-log` is the
//! workspace's only sanctioned caller of `std::io::stdout` /
//! `std::io::stderr` (enforced by `clippy::disallowed_methods`), so
//! production routes through [`oxide1090_log::out`]'s global functions
//! instead of building its own `OutChannel`.

use std::fmt;

use oxide1090_log::out::{self, OutChannel};

use crate::cli;

/// Something `--help` usage text can be written to and flushed on: either
/// the real process stdout channel (via [`oxide1090_log::out`]'s global
/// functions) or, in tests, an in-memory [`OutChannel`].
pub(crate) trait Channel {
    /// Writes one line.
    fn line(&self, args: fmt::Arguments<'_>);
    /// Flushes anything buffered.
    fn flush(&self);
}

/// The real process stdout channel, via [`oxide1090_log::out`]'s global
/// functions.
pub(crate) struct Stdout;

impl Channel for Stdout {
    fn line(&self, args: fmt::Arguments<'_>) {
        out::line(args);
    }

    fn flush(&self) {
        out::flush();
    }
}

/// The real process's unleveled stderr channel, via [`oxide1090_log::out`]'s
/// global functions. Used for usage text printed after a CLI error.
pub(crate) struct Stderr;

impl Channel for Stderr {
    fn line(&self, args: fmt::Arguments<'_>) {
        out::err_line(args);
    }

    fn flush(&self) {
        out::err_flush();
    }
}

impl<W: std::io::Write + Send> Channel for OutChannel<W> {
    fn line(&self, args: fmt::Arguments<'_>) {
        Self::line(self, args);
    }

    fn flush(&self) {
        Self::flush(self);
    }
}

/// Builds the usage text listing `help` and every subcommand and its
/// aliases.
#[must_use]
pub(crate) fn usage_text() -> String {
    let mut lines = vec![
        "cargo xtask <subcommand>".to_owned(),
        String::new(),
        "Subcommands:".to_owned(),
        "  help (--help, -h)".to_owned(),
    ];
    for (name, aliases) in cli::names_and_aliases() {
        let line = if aliases.is_empty() {
            format!("  {name}")
        } else {
            format!("  {name} ({})", aliases.join(", "))
        };
        lines.push(line);
    }
    lines.join("\n")
}

/// Writes the usage text to `channel` as one line, then flushes it.
pub(crate) fn write_usage(channel: &impl Channel) {
    channel.line(format_args!("{}", usage_text()));
    channel.flush();
}

#[cfg(test)]
mod tests {
    use std::io;
    use std::sync::{Arc, Mutex};

    use super::{OutChannel, Stderr, Stdout, usage_text, write_usage};

    #[derive(Debug, Clone, Default)]
    struct SharedBuffer(Arc<Mutex<Vec<u8>>>);

    impl io::Write for SharedBuffer {
        fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
            self.0
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .extend_from_slice(buf);
            Ok(buf.len())
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn usage_text_lists_every_subcommand() {
        let text = usage_text();
        assert!(text.starts_with("cargo xtask <subcommand>"));
        assert!(text.contains("  help (--help, -h)"));
        assert!(text.contains("  ci"));
        assert!(text.contains("  build (b)"));
    }

    #[test]
    fn write_usage_writes_one_line_to_the_stdout_channel() {
        let shared = SharedBuffer::default();
        let channel = OutChannel::new(shared.clone());
        write_usage(&channel);
        let written = String::from_utf8(
            shared
                .0
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .clone(),
        )
        .expect("valid utf-8");
        assert_eq!(written, format!("{}\n", usage_text()));
        // Program output on the stdout channel never carries the
        // diagnostic log's journald priority prefix.
        assert!(!written.starts_with('<'));
    }

    #[test]
    fn real_stdout_and_stderr_channels_do_not_panic() {
        // Exercises the production `Channel` impls against the real
        // process stdout/stderr channels; formatted content is covered
        // above against an in-memory `OutChannel` instead, so these
        // tests never race each other over captured output.
        write_usage(&Stdout);
        write_usage(&Stderr);
    }
}
