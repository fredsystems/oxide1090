// Copyright (C) 2026 Fred Clausen
// SPDX-License-Identifier: GPL-3.0-or-later

//! The directive language of `decode_dump`, run in process against `Decoder`.
//!
//! Configuration directives may appear anywhere, as in `decode_dump`: they
//! are applied through `Decoder::config_mut`, which leaves the ICAO filter
//! alone. The one exception is `!nfix`, which sizes the CRC tables and so is
//! an error after the first frame, in C and here alike (both print an `error`
//! line).

use std::fmt::Write as _;

use oxide1090_crc::ErrorCorrection;
use oxide1090_modes::{
    DecodeAll, DecodeConfig, DecodeStats, Decoder, FixDf, GarbagePorts, NetIngest, NetVerbatim,
    decode_mode_a_message,
};
use oxide1090_modes_message::ModesMessage;

use super::c_dump::{Kind, render_block};

/// An ICAO filter operation requested before the decoder exists.
#[derive(Clone, Copy)]
enum FilterOp {
    Add(u32),
    Expire,
}

/// `decode_dump.c`'s `main` and `directive`, driving a [`Decoder`].
pub(crate) struct Interpreter {
    correction: ErrorCorrection,
    config: DecodeConfig,
    decoder: Option<Decoder>,
    pending: Vec<FilterOp>,
    remote: i8,
    timestamp: i64,
    stats: DecodeStats,
    /// The blocks (and `error` lines) rendered so far.
    pub(crate) out: Vec<u8>,
    /// How many frame blocks were rendered.
    pub(crate) frames: usize,
}

impl Interpreter {
    pub(crate) fn new() -> Self {
        Self {
            correction: ErrorCorrection::OneBit,
            config: DecodeConfig::default(),
            decoder: None,
            pending: Vec::new(),
            remote: 0,
            timestamp: 0,
            stats: DecodeStats::default(),
            out: Vec::new(),
            frames: 0,
        }
    }

    /// Builds the decoder now (C builds its CRC tables at the first
    /// frame), replaying the filter operations seen so far.
    pub(crate) fn start(&mut self) {
        if self.decoder.is_none() {
            let mut decoder = Decoder::new(self.correction, self.config);
            for op in self.pending.drain(..) {
                match op {
                    FilterOp::Add(addr) => decoder.icao_filter_mut().add(addr),
                    FilterOp::Expire => decoder.icao_filter_mut().expire(),
                }
            }
            self.decoder = Some(decoder);
        }
    }

    fn error(&mut self, text: &str) {
        writeln!(StringSink(&mut self.out), "error {text}").expect("writing to a Vec");
    }

    /// Applies one input line.
    pub(crate) fn apply(&mut self, line: &str) {
        let text = line.split('#').next().unwrap_or("");
        let text = text.trim_end_matches([' ', '\t', '\r', '\n']);
        let text = text.trim_start_matches([' ', '\t']);
        if text.is_empty() {
            return;
        }

        if let Some(directive) = text.strip_prefix('!') {
            if self.directive(directive).is_err() {
                self.error(text);
            }
            return;
        }

        match parse_hex(text) {
            Some(bytes) if bytes.len() == 2 => self.mode_a(text, &bytes),
            Some(bytes) if matches!(bytes.len(), 7 | 14) => self.frame(text, &bytes),
            _ => self.error(text),
        }
    }

    /// A Mode A/C frame: `decodeModeAMessage` from the 16-bit value.
    fn mode_a(&mut self, text: &str, bytes: &[u8]) {
        self.start();
        let mut padded = [0_u8; 14];
        padded[..bytes.len()].copy_from_slice(bytes);
        let mut mm = ModesMessage {
            msg: padded,
            remote: self.remote,
            timestamp: self.timestamp,
            ..ModesMessage::default()
        };
        decode_mode_a_message(&mut mm, u32::from(padded[0]) << 8 | u32::from(padded[1]));
        render_block(text, Kind::ModeA, &mm, self.stats, &mut self.out);
        self.frames += 1;
    }

    fn frame(&mut self, text: &str, bytes: &[u8]) {
        self.start();
        let decoder = self.decoder.as_mut().expect("started");

        let mut padded = [0_u8; 14];
        padded[..bytes.len()].copy_from_slice(bytes);
        let msgbits = u32::try_from(bytes.len() * 8).expect("small");
        let mut mm = ModesMessage {
            msg: padded,
            msgbits: i32::try_from(msgbits).expect("small"),
            remote: self.remote,
            timestamp: self.timestamp,
            ..ModesMessage::default()
        };

        // Scoring takes its own copy, as the harness's scratch buffer does.
        let score = decoder.score(&padded, msgbits);
        let result = decoder.decode(&mut mm, &mut self.stats);

        let kind = Kind::ModeS {
            score,
            result: result.as_c(),
        };
        render_block(text, kind, &mm, self.stats, &mut self.out);
        self.frames += 1;
    }

    /// The configuration, wherever it lives: in the decoder once it
    /// exists, as C's `Modes.*` always is.
    fn config_mut(&mut self) -> &mut DecodeConfig {
        match &mut self.decoder {
            Some(decoder) => decoder.config_mut(),
            None => &mut self.config,
        }
    }

    fn directive(&mut self, text: &str) -> Result<(), ()> {
        let mut tokens = text.split([' ', '\t']).filter(|token| !token.is_empty());
        let name = tokens.next().ok_or(())?;
        let arg = tokens.next();
        if tokens.next().is_some() {
            return Err(());
        }

        if name == "expire" {
            if arg.is_some() {
                return Err(());
            }
            self.filter_op(FilterOp::Expire);
            return Ok(());
        }
        let arg = arg.ok_or(())?;

        match name {
            "nfix" => {
                // Sizes the CRC tables, so it is too late once they exist.
                if self.decoder.is_some() {
                    return Err(());
                }
                self.correction = match parse_unsigned(arg, 10).ok_or(())? {
                    0 => ErrorCorrection::Off,
                    1 => ErrorCorrection::OneBit,
                    2 => ErrorCorrection::TwoBit,
                    _ => return Err(()),
                };
            }
            "fixdf" => {
                self.config_mut().fix_df = if parse_flag(arg)? {
                    FixDf::Enabled
                } else {
                    FixDf::Disabled
                };
            }
            "decode_all" => {
                self.config_mut().decode_all = if parse_flag(arg)? {
                    DecodeAll::Enabled
                } else {
                    DecodeAll::Disabled
                };
            }
            "verbatim" => {
                self.config_mut().net_verbatim = if parse_flag(arg)? {
                    NetVerbatim::Enabled
                } else {
                    NetVerbatim::Disabled
                };
            }
            "ingest" => {
                self.config_mut().net_ingest = if parse_flag(arg)? {
                    NetIngest::Enabled
                } else {
                    NetIngest::Disabled
                };
            }
            "garbage" => {
                self.config_mut().garbage_ports = if parse_flag(arg)? {
                    GarbagePorts::Configured
                } else {
                    GarbagePorts::Unset
                };
            }
            "remote" => self.remote = i8::from(parse_flag(arg)?),
            "timestamp" => {
                let value = arg
                    .strip_prefix("0x")
                    .or_else(|| arg.strip_prefix("0X"))
                    .map_or_else(
                        || parse_unsigned(arg, 10),
                        |digits| parse_unsigned(digits, 16),
                    )
                    .ok_or(())?;
                self.timestamp = i64::try_from(value).map_err(|_| ())?;
            }
            "icao" => {
                let value = parse_unsigned(arg, 16).ok_or(())?;
                self.filter_op(FilterOp::Add(u32::try_from(value).map_err(|_| ())?));
            }
            _ => return Err(()),
        }
        Ok(())
    }

    fn filter_op(&mut self, op: FilterOp) {
        match (&mut self.decoder, op) {
            (Some(decoder), FilterOp::Add(addr)) => decoder.icao_filter_mut().add(addr),
            (Some(decoder), FilterOp::Expire) => decoder.icao_filter_mut().expire(),
            (None, op) => self.pending.push(op),
        }
    }
}

/// `fmt::Write` over a byte buffer.
struct StringSink<'a>(&'a mut Vec<u8>);

impl std::fmt::Write for StringSink<'_> {
    fn write_str(&mut self, text: &str) -> std::fmt::Result {
        self.0.extend_from_slice(text.as_bytes());
        Ok(())
    }
}

/// Decimal or hex (the caller strips any `0x`), unsigned, nothing else.
fn parse_unsigned(text: &str, radix: u32) -> Option<u64> {
    if text.is_empty() || text.starts_with(['-', '+', ' ', '\t']) {
        return None;
    }
    u64::from_str_radix(text, radix).ok()
}

fn parse_flag(text: &str) -> Result<bool, ()> {
    match text {
        "0" => Ok(false),
        "1" => Ok(true),
        _ => Err(()),
    }
}

/// The whole text as hex, or `None` when it is empty, odd-length, or not
/// all hex.
pub(crate) fn parse_hex(text: &str) -> Option<Vec<u8>> {
    if text.is_empty() || !text.len().is_multiple_of(2) || !text.is_ascii() {
        return None;
    }
    text.as_bytes()
        .chunks(2)
        .map(|pair| u8::from_str_radix(std::str::from_utf8(pair).ok()?, 16).ok())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(lines: &[&str]) -> (String, usize) {
        let mut interpreter = Interpreter::new();
        for line in lines {
            interpreter.apply(line);
        }
        (
            String::from_utf8(interpreter.out).expect("ASCII output"),
            interpreter.frames,
        )
    }

    #[test]
    fn malformed_lines_print_an_error_and_continue() {
        let (out, frames) = run(&["!nope 1", "!fixdf 2", "abc", "!expire 1", "!nfix 3"]);
        assert_eq!(frames, 0);
        assert_eq!(
            out,
            "error !nope 1\nerror !fixdf 2\nerror abc\nerror !expire 1\nerror !nfix 3\n"
        );
    }

    #[test]
    fn nfix_is_an_error_after_the_first_frame() {
        let (out, frames) = run(&["!nfix 0", "0000", "!nfix 1"]);
        assert_eq!(frames, 1);
        assert!(out.ends_with("error !nfix 1\n"));
    }

    #[test]
    fn comments_and_blank_lines_are_ignored() {
        let (out, frames) = run(&["", "   # nothing", "!decode_all 1 # on"]);
        assert_eq!((out.as_str(), frames), ("", 0));
    }

    #[test]
    fn a_mode_a_frame_renders_a_modeac_block() {
        let (out, frames) = run(&["1200"]);
        assert_eq!(frames, 1);
        assert!(out.starts_with("frame 1200\nmodeac\n"));
        assert!(out.ends_with("cpr_filtered=0\n\n"));
    }

    #[test]
    fn a_frame_block_has_score_and_result_and_the_frame_in_lower_case() {
        let (out, frames) = run(&["8D4840D6202CC371C32CE0576098"]);
        assert_eq!(frames, 1);
        assert!(out.starts_with("frame 8d4840d6202cc371c32ce0576098\nscore "));
        assert!(out.contains("\nresult 0\n"));
    }

    #[test]
    fn timestamps_accept_decimal_and_hex() {
        let (out, _) = run(&[
            "!timestamp 0x10",
            "!timestamp 16",
            "!timestamp -1",
            "!timestamp 0x",
        ]);
        assert_eq!(out, "error !timestamp -1\nerror !timestamp 0x\n");
    }
}
