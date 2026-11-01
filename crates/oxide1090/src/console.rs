// Copyright (C) 2026 Fred Clausen
// SPDX-License-Identifier: GPL-3.0-or-later

//! The production [`Console`]: the command-line parser's output, routed to `oxide1090-log`.

use oxide1090_cli::Console;
use oxide1090_log::{info_ts, out};

/// [`Console`] over the process's `oxide1090-log` channels.
///
/// `out` is the byte-exact stdout channel, `err` the unleveled stderr channel, and a timestamped
/// line is an `info_ts!` line, which is `[YYYY-MM-DD HH:MM:SS.mmm ZONE] <message>\n` (readsb's
/// `log_with_timestamp`) outside journald.
#[derive(Debug, Default)]
pub(crate) struct LogConsole;

impl Console for LogConsole {
    fn out(&mut self, bytes: &[u8]) {
        out::write(bytes);
    }

    fn err(&mut self, bytes: &[u8]) {
        out::err_write(bytes);
    }

    fn log_timestamped(&mut self, message: &str) {
        info_ts!("{}", message);
    }
}
