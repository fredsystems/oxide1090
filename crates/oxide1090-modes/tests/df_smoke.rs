// Copyright (C) 2026 Fred Clausen
// SPDX-License-Identifier: GPL-3.0-or-later

//! A smoke-test differential of the decode against the C reference's
//! `decode_dump` harness (see `harness/README.md`): the frame-level decode of
//! every downlink format, the extended squitter decoders of DF17 and DF18, and
//! the Mode A/C decoder.
//!
//! The input is a set of scenarios, each an ordered `decode_dump` program:
//! configuration directives (`!nfix`, `!fixdf`, `!decode_all`, `!verbatim`,
//! `!ingest`, `!garbage`), then frames interleaved with `!icao`, `!expire`,
//! `!remote`, and `!timestamp`. The order matters because decode owns the ICAO
//! filter. A small in-test interpreter of that directive language drives
//! `Decoder` the way `decode_dump.c` drives readsb, renders every block in
//! `decode_dump`'s format, and the test compares the blocks byte for byte.
//!
//! Configuration directives may appear anywhere, as in `decode_dump`:
//! the interpreter applies them through `Decoder::config_mut`, which leaves
//! the ICAO filter alone. The one exception is `!nfix`, which sizes the CRC
//! tables and so is an error after the first frame, in C and here alike (both
//! print an `error` line).
//!
//! Two kinds of scenario:
//!
//! - random ones, built by `Builder` from a seeded generator: a mix of all
//!   downlink formats with ICAO-filter and network-metadata directives, and
//!   extended-squitter-heavy ones whose ME fields are structured per type
//!   code (every family, with the boundary values of each field), for every
//!   DF18 control field, with bit errors, and with configuration changes
//!   between frames;
//! - scripted sweeps, which walk a field through its whole range: the surface
//!   movement scale, every 12-bit altitude code, every identity code, every
//!   velocity heading and airspeed, the target state fields, the operational
//!   status layouts, and a dense grid of ground velocity components for the
//!   `sqrtf`/`atan2f` arithmetic (the largest of which is split into chunks so
//!   no more than one chunk's output is held at a time), and every one of the
//!   65536 Mode A/C codes.
//!
//! Skipped, not failed, when `OXIDE1090_READSB_HARNESS` is unset, so
//! `cargo test` outside the Nix dev shell still passes. The skip is reported
//! with `eprintln!`; an integration test under `tests/` is test code end to
//! end, so `clippy.toml`'s `allow-print-in-tests` applies.

use std::fs;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

use oxide1090_difftest::Harness;

use support::{Coverage, assert_coverage, compare_scenario, scenarios};

/// Scenario generation, the directive interpreter, and block rendering.
/// Helpers live in a `cfg(test)` module so the test-code allowances of
/// `clippy.toml` (`expect`, indexing) apply to them.
#[cfg(test)]
mod support {
    use std::collections::HashMap;
    use std::fmt::Write as _;
    use std::path::Path;
    use std::time::Duration;

    use oxide1090_crc::{ErrorCorrection, MessageBits, modes_checksum};
    use oxide1090_difftest::{Invocation, run};
    use oxide1090_modes::{
        DecodeAll, DecodeConfig, DecodeStats, Decoder, FixDf, GarbagePorts, NetIngest, NetVerbatim,
        decode_mode_a_message,
    };
    use oxide1090_modes_message::ModesMessage;
    use oxide1090_modes_message::c_dump::render_fields;

    /// How many mismatching blocks to describe before stopping the report.
    pub(crate) const REPORTED_MISMATCHES: usize = 5;

    /// `MAGIC_MLAT_TIMESTAMP` (readsb.h:356).
    const MAGIC_MLAT_TIMESTAMP: u64 = 0xFF00_4D4C_4154;

    // ---------------------------------------------------------------------
    // The interpreter of decode_dump's directive language.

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
    fn parse_hex(text: &str) -> Option<Vec<u8>> {
        if text.is_empty() || !text.len().is_multiple_of(2) || !text.is_ascii() {
            return None;
        }
        text.as_bytes()
            .chunks(2)
            .map(|pair| u8::from_str_radix(std::str::from_utf8(pair).ok()?, 16).ok())
            .collect()
    }

    /// Which header a block carries: a frame's score and result, or Mode A/C's
    /// bare `modeac` line.
    #[derive(Clone, Copy)]
    enum Kind {
        ModeS { score: i32, result: i32 },
        ModeA,
    }

    /// One block in `decode_dump`'s format.
    fn render_block(
        text: &str,
        kind: Kind,
        mm: &ModesMessage,
        stats: DecodeStats,
        out: &mut Vec<u8>,
    ) {
        let mut head = String::new();
        writeln!(head, "frame {}", text.to_ascii_lowercase()).expect("writing to a String");
        match kind {
            Kind::ModeS { score, result } => {
                writeln!(head, "score {score}\nresult {result}").expect("writing to a String");
            }
            Kind::ModeA => head.push_str("modeac\n"),
        }
        out.extend_from_slice(head.as_bytes());
        render_fields(mm, out);
        out.extend_from_slice(format!("cpr_filtered={}\n\n", stats.cpr_filtered).as_bytes());
    }

    // ---------------------------------------------------------------------
    // Scenario generation.

    /// xorshift64: deterministic, seeded, good enough for test input.
    struct Rng(u64);

    impl Rng {
        const fn next(&mut self) -> u64 {
            let mut x = self.0;
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            self.0 = x;
            x
        }

        /// Uniform in `0..n` (`n > 0`).
        fn below(&mut self, n: u32) -> u32 {
            u32::try_from(self.next() % u64::from(n)).expect("below n fits u32")
        }

        fn byte(&mut self) -> u8 {
            u8::try_from(self.next() >> 56).expect("a byte")
        }

        fn chance(&mut self, percent: u32) -> bool {
            self.below(100) < percent
        }

        fn address(&mut self) -> u32 {
            u32::try_from(self.next() >> 40).expect("24 bits")
        }

        /// 56 random bits: a whole ME field.
        const fn me(&mut self) -> u64 {
            self.next() >> 8
        }

        /// A random element of a non-empty slice.
        fn pick<T: Copy>(&mut self, items: &[T]) -> T {
            let index = usize::try_from(self.below(u32::try_from(items.len()).expect("small")))
                .expect("small");
            items[index]
        }
    }

    /// A frame of `body` plus three parity bytes giving CRC syndrome `syndrome`.
    fn with_syndrome(body: &[u8], bits: MessageBits, syndrome: u32) -> Vec<u8> {
        let mut frame = [0_u8; 14];
        frame[..body.len()].copy_from_slice(body);
        let n = bits.bytes();
        let parity = modes_checksum(&frame, bits) ^ syndrome;
        frame[n - 3..n].copy_from_slice(&parity.to_be_bytes()[1..]);
        frame[..n].to_vec()
    }

    fn flip(frame: &mut [u8], bit: usize) {
        frame[bit / 8] ^= 0x80 >> (bit % 8);
    }

    fn address_bytes(addr: u32) -> [u8; 3] {
        let [_, a, b, c] = addr.to_be_bytes();
        [a, b, c]
    }

    /// One scenario: a `decode_dump` program plus the C output to compare with.
    pub(crate) struct Scenario {
        pub(crate) name: &'static str,
        /// The `decode_dump` input.
        pub(crate) input: String,
        /// The blocks the Rust interpreter renders for `input`.
        pub(crate) blocks: Vec<u8>,
        pub(crate) frames: usize,
    }

    /// Replays `input` through the Rust interpreter, which is the Rust side of
    /// a scenario.
    fn replay(name: &'static str, input: String) -> Scenario {
        let mut check = Interpreter::new();
        for line in input.lines() {
            check.apply(line);
        }
        Scenario {
            name,
            input,
            frames: check.frames,
            blocks: check.out,
        }
    }

    /// Builds a scenario's input line by line.
    struct Builder {
        rng: Rng,
        lines: String,
        pool: Vec<u32>,
    }

    impl Builder {
        fn new(seed: u64, header: &[&str]) -> Self {
            let mut builder = Self {
                rng: Rng(seed),
                lines: String::new(),
                pool: Vec::new(),
            };
            for directive in header {
                builder.directive(directive);
            }
            builder
        }

        fn directive(&mut self, line: &str) {
            self.lines.push_str(line);
            self.lines.push('\n');
        }

        /// Adds a frame, in upper or lower case hex at random.
        fn frame(&mut self, frame: &[u8]) {
            let mut hex = String::new();
            for byte in frame {
                write!(hex, "{byte:02x}").expect("writing to a String");
            }
            if self.rng.chance(30) {
                hex.make_ascii_uppercase();
            }
            self.lines.push_str(&hex);
            self.lines.push('\n');
        }

        /// An address from the pool, or a fresh random one.
        fn sender(&mut self) -> u32 {
            if !self.pool.is_empty() && self.rng.chance(75) {
                let index = usize::try_from(
                    self.rng
                        .below(u32::try_from(self.pool.len()).expect("small")),
                )
                .expect("small");
                self.pool[index]
            } else {
                self.rng.address()
            }
        }

        /// Flips `count` distinct random bits of `frame`.
        fn damage(&mut self, frame: &mut [u8], count: u32) {
            let mut flipped = Vec::new();
            while u32::try_from(flipped.len()).expect("small") < count {
                let bit = usize::try_from(
                    self.rng
                        .below(u32::try_from(frame.len() * 8).expect("small")),
                )
                .expect("small");
                if !flipped.contains(&bit) {
                    flip(frame, bit);
                    flipped.push(bit);
                }
            }
        }

        fn random_body(&mut self, first: u8, len: usize) -> Vec<u8> {
            let mut body = vec![first];
            body.extend((1..len).map(|_| self.rng.byte()));
            body
        }

        /// A Comm-B payload: random, empty, or shaped like BDS 1,0 or 2,0.
        fn mb(&mut self) -> [u8; 7] {
            let mut mb = [0_u8; 7];
            for byte in &mut mb {
                *byte = self.rng.byte();
            }
            match self.rng.below(6) {
                0 => mb[0] = 0x10,
                1 | 2 => mb = [0; 7],
                3 | 4 => {
                    // BDS 2,0: eight characters of the 6-bit set that is
                    // valid in an identification.
                    let mut bits = 0_u64;
                    for _ in 0..8 {
                        let code = match self.rng.below(3) {
                            0 => 1 + self.rng.below(26),
                            1 => 48 + self.rng.below(10),
                            _ => 32,
                        };
                        bits = bits << 6 | u64::from(code);
                    }
                    let [_, _, b0, b1, b2, b3, b4, b5] = bits.to_be_bytes();
                    mb = [0x20, b0, b1, b2, b3, b4, b5];
                }
                _ => {}
            }
            mb
        }

        fn short_address_parity(&mut self) {
            let df = [0_u8, 4, 5][usize::try_from(self.rng.below(3)).expect("small")];
            let first = df << 3 | (self.rng.byte() & 7);
            let body = self.random_body(first, 4);
            let sender = self.sender();
            let mut frame = with_syndrome(&body, MessageBits::Short, sender);
            if self.rng.chance(20) {
                let count = 1 + self.rng.below(2);
                self.damage(&mut frame, count);
            }
            self.frame(&frame);
        }

        fn long_address_parity(&mut self) {
            let df = [16_u8, 20, 21, 24, 25, 26, 27, 28, 29, 30, 31]
                [usize::try_from(self.rng.below(11)).expect("small")];
            let first = df << 3 | (self.rng.byte() & 7);
            let mut body = self.random_body(first, 11);
            if matches!(df, 20 | 21) {
                if self.rng.chance(75) {
                    // Comm-B is only decoded when DR is zero.
                    body[1] &= 0x07;
                }
                body[4..11].copy_from_slice(&self.mb());
            } else if df == 16 && self.rng.chance(50) {
                body[4] = 0x30;
            }
            let sender = self.sender();
            let mut frame = with_syndrome(&body, MessageBits::Long, sender);
            if self.rng.chance(20) {
                let count = 1 + self.rng.below(2);
                self.damage(&mut frame, count);
            }
            self.frame(&frame);
        }

        fn all_call(&mut self) {
            let addr = self.sender();
            let capability = self.rng.byte() & 7;
            let [a, b, c] = address_bytes(addr);
            let body = [0x58 | capability, a, b, c];
            let iid = match self.rng.below(10) {
                0..=5 => 0,
                6 | 7 => u32::from(self.rng.byte() & 0x7f),
                _ => u32::from(self.rng.byte()) << 7 | u32::from(self.rng.byte() & 0x7f),
            };
            let mut frame = with_syndrome(&body, MessageBits::Short, iid);
            match self.rng.below(10) {
                0..=2 => self.damage(&mut frame, 1),
                3 => self.damage(&mut frame, 2),
                4 => self.damage(&mut frame, 3),
                _ => {}
            }
            self.frame(&frame);
            if self.rng.chance(50) && !self.pool.contains(&addr) && self.pool.len() < 12 {
                self.pool.push(addr);
            }
        }

        /// A DF17 or DF18 with a random type code and random ME bits, and
        /// an optional bit-error pattern.
        fn extended_squitter(&mut self) {
            let df = if self.rng.chance(75) { 17_u8 } else { 18 };
            let addr = self.sender();
            let [a, b, c] = address_bytes(addr);
            let tc = u8::try_from(self.rng.below(32)).expect("5 bits");
            let mut body = vec![
                df << 3 | (self.rng.byte() & 7),
                a,
                b,
                c,
                tc << 3 | (self.rng.byte() & 7),
            ];
            body.extend((0..6).map(|_| self.rng.byte()));
            let mut frame = with_syndrome(&body, MessageBits::Long, 0);
            self.bit_errors(&mut frame);
            self.frame(&frame);
        }

        /// The bit-error pattern of an extended squitter, or none.
        fn bit_errors(&mut self, frame: &mut [u8]) {
            match self.rng.below(100) {
                0..=19 => {}
                20..=54 => self.damage(frame, 1),
                55..=74 => self.damage(frame, 2),
                75..=84 => self.damage(frame, 3),
                85..=94 => {
                    // One bit of the format, which `fixDF17msgtype` may repair.
                    let bit = usize::try_from(self.rng.below(5)).expect("small");
                    flip(frame, bit);
                }
                _ => {
                    // An error confined to the address bits.
                    let bit = 8 + usize::try_from(self.rng.below(24)).expect("small");
                    flip(frame, bit);
                }
            }
        }

        // ----- structured ME fields, one family per type code group

        /// Identification (type codes 1 to 4): mostly valid characters.
        fn me_ident(&mut self) -> u64 {
            let mut me = self.rng.me();
            put(&mut me, 1, 5, 1 + u64::from(self.rng.below(4)));
            for i in 0..8 {
                let code = if self.rng.chance(85) {
                    match self.rng.below(5) {
                        0 => u64::from(1 + self.rng.below(26)),
                        1 => u64::from(48 + self.rng.below(10)),
                        2 => 32,
                        3 => u64::from(45 + self.rng.below(3)),
                        _ => 0,
                    }
                } else {
                    u64::from(self.rng.below(64))
                };
                put(&mut me, 9 + 6 * i, 14 + 6 * i, code);
            }
            me
        }

        /// Surface position (type codes 5 to 8): the movement scale's
        /// boundaries as often as random codes.
        fn me_surface(&mut self) -> u64 {
            let mut me = self.rng.me();
            put(&mut me, 1, 5, 5 + u64::from(self.rng.below(4)));
            let movement = if self.rng.chance(50) {
                u64::from(self.rng.below(128))
            } else {
                self.rng.pick(&[
                    0, 1, 2, 3, 8, 9, 12, 13, 38, 39, 93, 94, 108, 109, 123, 124, 125, 126, 127,
                ])
            };
            put(&mut me, 6, 12, movement);
            me
        }

        /// Airborne position: every type code of the family, the zero
        /// pattern the CPR filter drops, and Q-bit, Gillham, and zero
        /// altitude codes.
        fn me_airborne(&mut self) -> u64 {
            let mut me = self.rng.me();
            let tc = self
                .rng
                .pick(&[0, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 20, 21, 22]);
            put(&mut me, 1, 5, tc);
            let altitude = match self.rng.below(10) {
                0 => 0,
                1..=4 => (self.rng.next() & 0xfff) | 0x10,
                5..=7 => self.rng.next() & 0xfef,
                _ => self.rng.next() & 0xfff,
            };
            put(&mut me, 9, 20, altitude);
            if self.rng.chance(15) {
                // The zero pattern: altitude 0, longitude 0, latitude with
                // twelve zero low bits, type 15.
                put(&mut me, 1, 5, if self.rng.chance(85) { 15 } else { tc });
                put(
                    &mut me,
                    9,
                    20,
                    if self.rng.chance(85) { 0 } else { altitude },
                );
                put(&mut me, 23, 39, (self.rng.next() & 0x1f) << 12);
                put(&mut me, 40, 56, u64::from(!self.rng.chance(85)));
            }
            me
        }

        /// A velocity component: zero, the ends, and everything between.
        fn component(&mut self) -> u64 {
            match self.rng.below(6) {
                0 => 0,
                1 => 1,
                2 => 1023,
                3 => u64::from(self.rng.below(16)),
                4 => u64::from(1008 + self.rng.below(16)),
                _ => u64::from(self.rng.below(1024)),
            }
        }

        /// Airborne velocity: subtypes 1 to 4 mostly, the others sometimes.
        fn me_velocity(&mut self) -> u64 {
            let mut me = self.rng.me();
            put(&mut me, 1, 5, 19);
            let subtype = if self.rng.chance(85) {
                1 + u64::from(self.rng.below(4))
            } else {
                self.rng.pick(&[0, 5, 6, 7])
            };
            put(&mut me, 6, 8, subtype);
            let first = self.component();
            put(&mut me, 26, 35, self.component());
            if matches!(subtype, 1 | 2) {
                put(&mut me, 15, 24, first);
            }
            me
        }

        /// The test message: subtype 7 mostly, with or without an identity.
        fn me_test(&mut self) -> u64 {
            let mut me = self.rng.me();
            put(&mut me, 1, 5, 23);
            let subtype = if self.rng.chance(60) {
                7
            } else {
                u64::from(self.rng.below(8))
            };
            put(&mut me, 6, 8, subtype);
            if self.rng.chance(25) {
                put(&mut me, 9, 21, 0);
            }
            me
        }

        /// Aircraft status: emergency and ACAS RA subtypes.
        fn me_status(&mut self) -> u64 {
            let mut me = self.rng.me();
            put(&mut me, 1, 5, 28);
            let subtype = self.rng.pick(&[1, 1, 2, 0, 3, 4, 5, 6, 7]);
            put(&mut me, 6, 8, subtype);
            if self.rng.chance(25) {
                put(&mut me, 12, 24, 0);
            }
            me
        }

        /// Target state and status: both versions, and the others.
        fn me_target(&mut self) -> u64 {
            let mut me = self.rng.me();
            put(&mut me, 1, 5, 29);
            let subtype = self.rng.pick(&[0, 0, 1, 1, 2, 3]);
            put(&mut me, 6, 7, subtype);
            if subtype == 0 && self.rng.chance(85) {
                // Version 1 is only decoded with the compatibility bit clear.
                put(&mut me, 11, 11, 0);
            }
            me
        }

        /// Operational status: subtypes 0 and 1, versions 0 to 2, and the
        /// reserved bits that gate the capability fields mostly zero.
        fn me_opstatus(&mut self) -> u64 {
            let mut me = self.rng.me();
            put(&mut me, 1, 5, 31);
            let subtype = if self.rng.chance(85) {
                u64::from(self.rng.below(2))
            } else {
                u64::from(self.rng.below(8))
            };
            put(&mut me, 6, 8, subtype);
            let version = if self.rng.chance(90) {
                u64::from(self.rng.below(3))
            } else {
                3 + u64::from(self.rng.below(5))
            };
            put(&mut me, 41, 43, version);
            for (first, last) in [(9, 10), (13, 14), (25, 26)] {
                if self.rng.chance(70) {
                    put(&mut me, first, last, 0);
                }
            }
            me
        }

        /// A DF17 or DF18 around one family's ME field.
        fn es_structured(&mut self) {
            let me = match self.rng.below(8) {
                0 => self.me_ident(),
                1 => self.me_surface(),
                2 | 3 => self.me_airborne(),
                4 => self.me_velocity(),
                5 => match self.rng.below(3) {
                    0 => self.me_test(),
                    1 => self.me_status(),
                    _ => self.me_target(),
                },
                6 => self.me_opstatus(),
                _ => {
                    // The type codes with no decoder, and random ones.
                    let mut me = self.rng.me();
                    let tc = self.rng.pick(&[24, 25, 26, 27, 30, 2, 13, 19, 28]);
                    put(&mut me, 1, 5, tc);
                    me
                }
            };
            let first = if self.rng.chance(65) {
                // DF17 with a capability: 4 and 5 are the ground and airborne
                // values the altitude decode depends on.
                0x80 | self.rng.pick(&[4, 5, 4, 5, 0, 1, 2, 3, 6, 7])
            } else {
                // DF18 with every control field.
                0x90 | u8::try_from(self.rng.below(8)).expect("3 bits")
            };
            let addr = self.sender();
            let mut frame = es_frame(first, addr, me);
            if self.rng.chance(10) {
                self.bit_errors(&mut frame);
            }
            self.frame(&frame);
        }

        /// A change of one configuration setting between frames.
        fn config_change(&mut self) {
            let flag = u8::from(self.rng.chance(50));
            let directive = match self.rng.below(20) {
                0..=5 => "decode_all",
                6..=9 => "fixdf",
                10..=13 => "verbatim",
                14..=16 => "ingest",
                17 | 18 => "garbage",
                // Too late once the first frame has been decoded: both
                // sides print an error line.
                _ => "nfix",
            };
            let value = if directive == "nfix" {
                self.rng.below(3)
            } else {
                u32::from(flag)
            };
            self.directive(&format!("!{directive} {value}"));
        }

        /// A frame of a downlink format decode has no use for.
        fn other_format(&mut self) {
            let df = [1_u8, 2, 3, 6, 7, 8, 9, 10, 12, 13, 14, 15, 19, 22, 23]
                [usize::try_from(self.rng.below(15)).expect("small")];
            let len = if df >= 16 { 14 } else { 7 };
            let first = df << 3 | (self.rng.byte() & 7);
            let body = self.random_body(first, len);
            self.frame(&body);
        }

        /// Frames with a zero first half, and truncated long frames.
        fn degenerate(&mut self) {
            match self.rng.below(5) {
                0 => self.frame(&[0; 7]),
                1 => self.frame(&[0; 14]),
                2 => {
                    let mut frame = vec![0_u8; 14];
                    frame[usize::try_from(7 + self.rng.below(7)).expect("small")] =
                        self.rng.byte() | 1;
                    self.frame(&frame);
                }
                _ => {
                    // A long frame cut to 7 bytes, as a Beast short frame.
                    let df = if self.rng.chance(50) { 17_u8 } else { 20 };
                    let mut body = self.random_body(df << 3, 11);
                    body[4] = 0x20;
                    let frame = with_syndrome(&body, MessageBits::Long, 0);
                    self.frame(&frame[..7]);
                }
            }
        }

        /// A change of `!remote` / `!timestamp`, for the scenarios with
        /// network input.
        fn metadata(&mut self) {
            let remote = u8::from(self.rng.chance(70));
            self.directive(&format!("!remote {remote}"));
            match self.rng.below(4) {
                0 => self.directive("!timestamp 0"),
                1 => self.directive(&format!("!timestamp 0x{MAGIC_MLAT_TIMESTAMP:X}")),
                2 => self.directive(&format!("!timestamp {MAGIC_MLAT_TIMESTAMP}")),
                _ => {
                    let timestamp = self.rng.next() >> 20;
                    self.directive(&format!("!timestamp {timestamp}"));
                }
            }
        }

        /// The mix of every downlink format, with filter directives and, for
        /// the network scenarios, metadata and configuration changes.
        fn run(&mut self, steps: usize, network: bool) {
            // Addresses in the DF18 range the garbage rule watches.
            self.pool.push(0x0089_9000 + self.rng.below(0x200));
            for _ in 0..steps {
                match self.rng.below(100) {
                    0..=3 => self.filter_add(),
                    4..=5 => self.directive("!expire"),
                    6..=9 if network => {
                        if self.rng.chance(35) {
                            self.config_change();
                        } else {
                            self.metadata();
                        }
                    }
                    6..=9 => {}
                    10..=24 => self.all_call(),
                    25..=44 => self.short_address_parity(),
                    45..=57 => self.long_address_parity(),
                    58..=69 => self.extended_squitter(),
                    70..=79 => self.es_structured(),
                    80..=89 => self.other_format(),
                    _ => self.degenerate(),
                }
            }
        }

        /// The mix of the extended squitter families, for every DF18 control
        /// field, with a few other formats, Mode A/C codes, and
        /// configuration changes between frames.
        fn run_es(&mut self, steps: usize, network: bool) {
            self.pool.push(0x0089_9000 + self.rng.below(0x200));
            for _ in 0..steps {
                match self.rng.below(100) {
                    0..=1 => self.filter_add(),
                    2 => self.directive("!expire"),
                    3..=6 if network => self.metadata(),
                    7..=10 => self.config_change(),
                    11..=14 => self.mode_a(),
                    15..=19 => self.extended_squitter(),
                    20..=22 => self.all_call(),
                    23..=24 => self.degenerate(),
                    _ => self.es_structured(),
                }
            }
        }

        fn filter_add(&mut self) {
            let addr = self.sender();
            self.directive(&format!("!icao {addr:06x}"));
            if self.pool.len() < 12 && !self.pool.contains(&addr) {
                self.pool.push(addr);
            }
        }

        /// A 2-byte Mode A/C line.
        fn mode_a(&mut self) {
            let value = self.rng.below(0x1_0000);
            writeln!(self.lines, "{value:04x}").expect("writing to a String");
        }

        fn finish(self, name: &'static str) -> Scenario {
            replay(name, self.lines)
        }
    }

    /// Sets the bits `first..=last` (C's numbering: bit 1 is the top bit of the
    /// 56-bit ME) of `me` to `value`.
    fn put(me: &mut u64, first: u32, last: u32, value: u64) {
        let mask = (1_u64 << (last - first + 1)) - 1;
        let shift = 56 - last;
        *me = (*me & !(mask << shift)) | ((value & mask) << shift);
    }

    /// A DF17/18 frame with a good CRC: `first` is the whole first byte
    /// (format and capability or control field).
    fn es_frame(first: u8, addr: u32, me: u64) -> Vec<u8> {
        let [a, b, c] = address_bytes(addr);
        let [_, m0, m1, m2, m3, m4, m5, m6] = me.to_be_bytes();
        with_syndrome(
            &[first, a, b, c, m0, m1, m2, m3, m4, m5, m6],
            MessageBits::Long,
            0,
        )
    }

    /// The audit's sample frames: one of each downlink format with its fields.
    const AUDIT_FRAMES: [&str; 14] = [
        "8D4840D6202CC371C32CE0576098",
        "5D4840D6F8740F",
        "5D4840D6F8740C",
        "21002B30BEC43B",
        "28001A5AE798D7",
        "02602B308D21EA",
        "A0002B302043C1D2A5C1E09282C0",
        "A8001A5AA0001838C4A8000ED502",
        "80602B3030000000000000A73B15",
        "924B9696202CC371C32CE0A072D9",
        "C0001122334455667788996928FA",
        "8D4840D6202CC371C32CE0576099",
        "8D4840D6202CC371C32CE057FFFF",
        "8D4840D6202CC3",
    ];

    fn audit(name: &'static str, header: &[&str]) -> Scenario {
        let mut builder = Builder::new(0x000a_0d17, header);
        for _ in 0..2 {
            for frame in AUDIT_FRAMES {
                builder.frame(&parse_hex(frame).expect("hex"));
            }
            builder.directive("!expire");
        }
        // The same frames again once the sender is known to the filter.
        builder.directive("!icao 4840d6");
        for frame in AUDIT_FRAMES {
            builder.frame(&parse_hex(frame).expect("hex"));
        }
        builder.finish(name)
    }

    fn generated(
        name: &'static str,
        seed: u64,
        header: &[&str],
        steps: usize,
        network: bool,
    ) -> Scenario {
        let mut builder = Builder::new(seed, header);
        builder.run(steps, network);
        builder.finish(name)
    }

    fn generated_es(
        name: &'static str,
        seed: u64,
        header: &[&str],
        steps: usize,
        network: bool,
    ) -> Scenario {
        let mut builder = Builder::new(seed, header);
        builder.run_es(steps, network);
        builder.finish(name)
    }

    /// A scripted scenario: `header`, then each frame in turn (upper case on
    /// every third, so both spellings are read).
    fn scripted(name: &'static str, header: &[&str], frames: &[Vec<u8>]) -> Scenario {
        let mut input = String::new();
        for directive in header {
            input.push_str(directive);
            input.push('\n');
        }
        for (index, frame) in frames.iter().enumerate() {
            let mut hex = String::new();
            for byte in frame {
                write!(hex, "{byte:02x}").expect("writing to a String");
            }
            if index % 3 == 0 {
                hex.make_ascii_uppercase();
            }
            input.push_str(&hex);
            input.push('\n');
        }
        replay(name, input)
    }

    // ----- scripted sweeps

    /// DF17 with capability 5, the airborne value.
    const DF17_AIRBORNE: u8 = 0x8d;
    /// DF17 with capability 4, the ground value.
    const DF17_GROUND: u8 = 0x8c;
    /// DF18 with control field 2 (fine TIS-B).
    const DF18_TISB: u8 = 0x92;
    /// DF18 with control field 6 (ADS-R).
    const DF18_ADSR: u8 = 0x96;

    /// The sender of every sweep frame.
    const SWEEP_ADDRESS: u32 = 0x0048_40d6;

    /// Every type code under every DF17 capability and DF18 control field,
    /// with ME fields of zeros, ones, alternating bits, and two random ones.
    fn sweep_type_codes() -> Scenario {
        let mut rng = Rng(0x7c_0001);
        let mut frames = Vec::new();
        for first in (0x80..0x88).chain(0x90..0x98) {
            for tc in 0..32_u64 {
                for fill in [
                    0,
                    !0,
                    0x2a_aaaa_aaaa_aaaa,
                    0x15_5555_5555_5555,
                    rng.me(),
                    rng.me(),
                ] {
                    let mut me = fill;
                    put(&mut me, 1, 5, tc);
                    frames.push(es_frame(first, SWEEP_ADDRESS, me));
                }
            }
        }
        scripted(
            "sweep: type codes x capability / control field",
            &[],
            &frames,
        )
    }

    /// The surface movement scale and headings, for DF17 and for both
    /// DF18 forms that look for an IMF.
    fn sweep_surface() -> Scenario {
        let mut rng = Rng(0x7c_0002);
        let mut frames = Vec::new();
        for first in [DF17_GROUND, DF17_AIRBORNE, DF18_TISB, DF18_ADSR] {
            for movement in 0..128_u64 {
                for (imf, status) in [(0, 0), (0, 1), (1, 0), (1, 1)] {
                    let mut me = rng.me();
                    put(&mut me, 1, 5, 5 + movement % 4);
                    put(&mut me, 6, 12, movement);
                    put(&mut me, 13, 13, status);
                    put(&mut me, 14, 20, (movement * 7) % 128);
                    put(&mut me, 21, 21, imf);
                    frames.push(es_frame(first, SWEEP_ADDRESS, me));
                }
            }
            for heading in 0..128_u64 {
                let mut me = rng.me();
                put(&mut me, 1, 5, 5 + heading % 4);
                put(&mut me, 6, 12, 1 + heading % 124);
                put(&mut me, 13, 13, 1);
                put(&mut me, 14, 20, heading);
                frames.push(es_frame(first, SWEEP_ADDRESS, me));
            }
        }
        scripted("sweep: surface movement and heading", &[], &frames)
    }

    /// Every 12-bit altitude code in a barometric and a geometric type code,
    /// for an airborne and for a grounded aircraft.
    fn sweep_altitude(name: &'static str, first: u8, tc: u64, step: usize) -> Scenario {
        let mut rng = Rng(0x7c_0003 + tc);
        let mut frames = Vec::new();
        for altitude in (0..0x1000_u64).step_by(step) {
            let mut me = rng.me();
            put(&mut me, 1, 5, tc);
            put(&mut me, 9, 20, altitude);
            put(&mut me, 22, 22, altitude & 1);
            frames.push(es_frame(first, SWEEP_ADDRESS, me));
        }
        scripted(name, &[], &frames)
    }

    /// Airborne positions around the CPR filter's zero pattern, for the
    /// DF17 and DF18 forms.
    fn sweep_cpr_filter() -> Scenario {
        let mut frames = Vec::new();
        for first in [DF17_AIRBORNE, DF17_GROUND, DF18_TISB, DF18_ADSR, 0x90] {
            for tc in [0_u64, 9, 14, 15, 16, 18, 20, 21, 22] {
                for altitude in [0_u64, 0x10, 0xc38] {
                    for lon in [0_u64, 1, 0x1ffff] {
                        for lat in [0_u64, 0x1000, 0x1f000, 0x1f001, 0xfff, 0x10000, 0x1ffff] {
                            for odd in [0_u64, 1] {
                                let mut me = 0;
                                put(&mut me, 1, 5, tc);
                                put(&mut me, 9, 20, altitude);
                                put(&mut me, 22, 22, odd);
                                put(&mut me, 23, 39, lat);
                                put(&mut me, 40, 56, lon);
                                frames.push(es_frame(first, SWEEP_ADDRESS, me));
                            }
                        }
                    }
                }
            }
        }
        scripted("sweep: CPR filter pattern", &[], &frames)
    }

    /// The raw ground velocity components worth walking: the ends, the
    /// first few, and every `step`th.
    fn components(step: usize) -> Vec<u64> {
        let mut values: Vec<u64> = (0..1024).step_by(step).collect();
        values.extend([1, 2, 3, 4, 5, 1021, 1022, 1023]);
        values.sort_unstable();
        values.dedup();
        values
    }

    /// A dense grid of ground velocity components of one subtype for the
    /// east-west values in `ew_range`, against every north-south value, with
    /// all four sign combinations.
    fn sweep_velocity_grid(
        name: &'static str,
        subtype: u64,
        ew_values: &[u64],
        ns_values: &[u64],
    ) -> Scenario {
        let mut rng = Rng(0x7c_0004 + subtype);
        let mut frames = Vec::new();
        for &ew in ew_values {
            for &ns in ns_values {
                for signs in 0..4_u64 {
                    let mut me = rng.me();
                    put(&mut me, 1, 5, 19);
                    put(&mut me, 6, 8, subtype);
                    put(&mut me, 14, 14, signs & 1);
                    put(&mut me, 15, 24, ew);
                    put(&mut me, 25, 25, signs >> 1);
                    put(&mut me, 26, 35, ns);
                    frames.push(es_frame(DF17_AIRBORNE, SWEEP_ADDRESS, me));
                }
            }
        }
        scripted(name, &[], &frames)
    }

    /// Random pairs of components, up to the ends of the range.
    fn sweep_velocity_random(name: &'static str, subtype: u64, seed: u64) -> Scenario {
        let mut rng = Rng(seed);
        let mut frames = Vec::new();
        for _ in 0..12_000 {
            let mut me = rng.me();
            put(&mut me, 1, 5, 19);
            put(&mut me, 6, 8, subtype);
            // Weighted to the large values, where the sums pass 2^24.
            for (first, last) in [(15, 24), (26, 35)] {
                let value = match rng.below(3) {
                    0 => 1023 - u64::from(rng.below(64)),
                    _ => u64::from(rng.below(1024)),
                };
                put(&mut me, first, last, value);
            }
            frames.push(es_frame(DF17_AIRBORNE, SWEEP_ADDRESS, me));
        }
        scripted(name, &[], &frames)
    }

    /// Velocity subtypes 3 and 4 (every heading and airspeed), and the
    /// vertical rate and GNSS-baro difference of all subtypes.
    fn sweep_velocity_other() -> Scenario {
        let mut rng = Rng(0x7c_0006);
        let mut frames = Vec::new();
        for subtype in [3_u64, 4] {
            for heading in 0..1024_u64 {
                for status in [0_u64, 1] {
                    let mut me = rng.me();
                    put(&mut me, 1, 5, 19);
                    put(&mut me, 6, 8, subtype);
                    put(&mut me, 14, 14, status);
                    put(&mut me, 15, 24, heading);
                    frames.push(es_frame(DF17_AIRBORNE, SWEEP_ADDRESS, me));
                }
            }
            for airspeed in 0..1024_u64 {
                for kind in [0_u64, 1] {
                    let mut me = rng.me();
                    put(&mut me, 1, 5, 19);
                    put(&mut me, 6, 8, subtype);
                    put(&mut me, 25, 25, kind);
                    put(&mut me, 26, 35, airspeed);
                    frames.push(es_frame(DF17_AIRBORNE, SWEEP_ADDRESS, me));
                }
            }
        }
        for subtype in 1..=4_u64 {
            for rate in 0..512_u64 {
                for (source, sign) in [(0_u64, 0_u64), (0, 1), (1, 0), (1, 1)] {
                    let mut me = rng.me();
                    put(&mut me, 1, 5, 19);
                    put(&mut me, 6, 8, subtype);
                    put(&mut me, 36, 36, source);
                    put(&mut me, 37, 37, sign);
                    put(&mut me, 38, 46, rate);
                    frames.push(es_frame(DF17_AIRBORNE, SWEEP_ADDRESS, me));
                }
            }
            for delta in 0..128_u64 {
                for sign in [0_u64, 1] {
                    let mut me = rng.me();
                    put(&mut me, 1, 5, 19);
                    put(&mut me, 6, 8, subtype);
                    put(&mut me, 49, 49, sign);
                    put(&mut me, 50, 56, delta);
                    frames.push(es_frame(DF17_AIRBORNE, SWEEP_ADDRESS, me));
                }
            }
        }
        scripted(
            "sweep: velocity subtypes 3, 4, vertical rate, delta",
            &[],
            &frames,
        )
    }

    /// Identification: every character code in every position of every type
    /// code, and every category.
    fn sweep_identification() -> Scenario {
        let mut rng = Rng(0x7c_0007);
        let mut frames = Vec::new();
        for tc in 1..=4_u64 {
            for position in 0..8_u32 {
                for code in 0..64_u64 {
                    let mut me = 0;
                    put(&mut me, 1, 5, tc);
                    put(&mut me, 6, 8, code % 8);
                    for slot in 0..8_u32 {
                        let filler = if slot == position {
                            code
                        } else {
                            1 + u64::from(slot) * 3
                        };
                        put(&mut me, 9 + 6 * slot, 14 + 6 * slot, filler);
                    }
                    frames.push(es_frame(DF17_AIRBORNE, SWEEP_ADDRESS, me));
                }
            }
        }
        for first in [DF17_AIRBORNE, DF18_TISB] {
            for tc in 1..=4_u64 {
                for subtype in 0..8_u64 {
                    let mut me = rng.me();
                    put(&mut me, 1, 5, tc);
                    put(&mut me, 6, 8, subtype);
                    frames.push(es_frame(first, SWEEP_ADDRESS, me));
                }
            }
        }
        scripted("sweep: identification", &[], &frames)
    }

    /// The test message and aircraft status: every identity code, every
    /// subtype and emergency state.
    fn sweep_status() -> Scenario {
        let mut rng = Rng(0x7c_0008);
        let mut frames = Vec::new();
        for id13 in 0..0x2000_u64 {
            let mut me = rng.me();
            put(&mut me, 1, 5, 23);
            put(&mut me, 6, 8, 7);
            put(&mut me, 9, 21, id13);
            frames.push(es_frame(DF17_AIRBORNE, SWEEP_ADDRESS, me));

            let mut me = rng.me();
            put(&mut me, 1, 5, 28);
            put(&mut me, 6, 8, 1);
            put(&mut me, 9, 11, id13 % 8);
            put(&mut me, 12, 24, id13);
            frames.push(es_frame(
                if id13 % 5 == 0 {
                    DF18_ADSR
                } else {
                    DF17_AIRBORNE
                },
                SWEEP_ADDRESS,
                me,
            ));
        }
        for tc in [23_u64, 28] {
            for subtype in 0..8_u64 {
                for emergency in 0..8_u64 {
                    for last in [0_u64, 1] {
                        let mut me = rng.me();
                        put(&mut me, 1, 5, tc);
                        put(&mut me, 6, 8, subtype);
                        put(&mut me, 9, 11, emergency);
                        put(&mut me, 56, 56, last);
                        for first in [DF17_AIRBORNE, DF18_TISB, DF18_ADSR] {
                            frames.push(es_frame(first, SWEEP_ADDRESS, me));
                        }
                    }
                }
            }
        }
        scripted("sweep: test message and aircraft status", &[], &frames)
    }

    /// Target state and status: every value of the altitude, pressure,
    /// heading, and mode fields, in both versions.
    fn sweep_target() -> Scenario {
        let mut rng = Rng(0x7c_0009);
        let mut frames = Vec::new();
        let push = |frames: &mut Vec<Vec<u8>>, me: u64, imf: u64| {
            let mut me = me;
            put(&mut me, 51, 51, imf);
            for first in [DF17_AIRBORNE, DF18_TISB] {
                frames.push(es_frame(first, SWEEP_ADDRESS, me));
            }
        };
        // Version 1: the whole altitude and heading ranges, and every
        // combination of the source and mode fields.
        for altitude in 0..1024_u64 {
            let mut me = rng.me();
            put(&mut me, 1, 5, 29);
            put(&mut me, 6, 7, 0);
            put(&mut me, 11, 11, 0);
            put(&mut me, 8, 9, altitude % 4);
            put(&mut me, 14, 15, (altitude / 4) % 4);
            put(&mut me, 16, 25, altitude);
            push(&mut frames, me, altitude % 2);
        }
        for heading in 0..512_u64 {
            for (h_source, track) in [(0_u64, 0_u64), (1, 0), (2, 1), (3, 1)] {
                let mut me = rng.me();
                put(&mut me, 1, 5, 29);
                put(&mut me, 6, 7, 0);
                put(&mut me, 11, 11, 0);
                put(&mut me, 26, 27, h_source);
                put(&mut me, 28, 36, heading);
                put(&mut me, 37, 37, track);
                push(&mut frames, me, 0);
            }
        }
        for combination in 0..1024_u64 {
            let mut me = rng.me();
            put(&mut me, 1, 5, 29);
            put(&mut me, 6, 7, 0);
            put(&mut me, 11, 11, 0);
            put(&mut me, 8, 9, combination % 4);
            put(&mut me, 14, 15, (combination / 4) % 4);
            put(&mut me, 26, 27, (combination / 16) % 4);
            put(&mut me, 38, 39, (combination / 64) % 4);
            put(&mut me, 52, 53, combination / 256);
            put(&mut me, 54, 56, combination % 8);
            push(&mut frames, me, 0);
        }
        // Subtypes 0 with the compatibility bit set, 2, and 3.
        for subtype in [0_u64, 2, 3] {
            let mut me = rng.me();
            put(&mut me, 1, 5, 29);
            put(&mut me, 6, 7, subtype);
            put(&mut me, 11, 11, 1);
            push(&mut frames, me, 1);
        }
        // Version 2.
        for altitude in 0..2048_u64 {
            for is_fms in [0_u64, 1] {
                let mut me = rng.me();
                put(&mut me, 1, 5, 29);
                put(&mut me, 6, 7, 1);
                put(&mut me, 9, 9, is_fms);
                put(&mut me, 10, 20, altitude);
                push(&mut frames, me, 0);
            }
        }
        for pressure in 0..512_u64 {
            let mut me = rng.me();
            put(&mut me, 1, 5, 29);
            put(&mut me, 6, 7, 1);
            put(&mut me, 21, 29, pressure);
            push(&mut frames, me, 1);
        }
        for heading in 0..512_u64 {
            for status in [0_u64, 1] {
                let mut me = rng.me();
                put(&mut me, 1, 5, 29);
                put(&mut me, 6, 7, 1);
                put(&mut me, 30, 30, status);
                put(&mut me, 31, 39, heading);
                push(&mut frames, me, 0);
            }
        }
        for modes in 0..256_u64 {
            let mut me = rng.me();
            put(&mut me, 1, 5, 29);
            put(&mut me, 6, 7, 1);
            put(&mut me, 47, 47, modes / 128);
            put(&mut me, 48, 54, modes % 128);
            push(&mut frames, me, 0);
        }
        scripted("sweep: target state and status", &[], &frames)
    }

    /// Operational status: every subtype and version, with every combination
    /// of the reserved bits that gate the capability fields, and random
    /// values in the rest.
    fn sweep_opstatus() -> Scenario {
        let mut rng = Rng(0x7c_000a);
        let mut frames = Vec::new();
        for subtype in 0..8_u64 {
            for version in 0..8_u64 {
                for gates in 0..64_u64 {
                    let mut me = rng.me();
                    put(&mut me, 1, 5, 31);
                    put(&mut me, 6, 8, subtype);
                    put(&mut me, 41, 43, version);
                    put(&mut me, 9, 10, gates % 4);
                    put(&mut me, 13, 14, (gates / 4) % 4);
                    put(&mut me, 25, 26, gates / 16);
                    let first = [DF17_AIRBORNE, DF17_GROUND, DF18_TISB, DF18_ADSR]
                        [usize::try_from(gates % 4).expect("small")];
                    frames.push(es_frame(first, SWEEP_ADDRESS, me));
                }
            }
        }
        for _ in 0..2000 {
            let mut me = rng.me();
            put(&mut me, 1, 5, 31);
            put(&mut me, 6, 8, rng.pick(&[0, 1]));
            put(&mut me, 41, 43, rng.pick(&[0, 1, 2]));
            for (first, last) in [(9, 10), (13, 14), (25, 26)] {
                put(&mut me, first, last, 0);
            }
            frames.push(es_frame(DF17_AIRBORNE, SWEEP_ADDRESS, me));
        }
        scripted("sweep: operational status", &[], &frames)
    }

    /// Mode A/C: 16-bit codes `from..to`, one 2-byte line each.
    fn sweep_mode_a(name: &'static str, from: u32, to: u32) -> Scenario {
        let mut input = String::new();
        for value in from..to {
            writeln!(input, "{value:04x}").expect("writing to a String");
        }
        replay(name, input)
    }

    /// A scenario waiting to be built: a name and how to build it.
    pub(crate) type Spec = Box<dyn Fn() -> Scenario + Send + Sync>;

    fn spec(build: impl Fn() -> Scenario + Send + Sync + 'static) -> Spec {
        Box::new(build)
    }

    /// Every scenario, in a fixed order, each built when asked for so that
    /// the large ones are not all held at once.
    pub(crate) fn scenarios() -> Vec<Spec> {
        let mut specs = frame_scenarios();
        specs.extend(es_scenarios());
        specs.extend(sweep_scenarios());
        specs.extend(velocity_grid_scenarios());
        specs.extend(mode_a_scenarios());
        specs
    }

    /// The mix of every downlink format, in each configuration.
    fn frame_scenarios() -> Vec<Spec> {
        vec![
            spec(|| audit("audit", &[])),
            spec(|| audit("audit, decode_all", &["!decode_all 1"])),
            spec(|| generated("nfix 1", 0x5eed_0001, &[], 700, false)),
            spec(|| generated("nfix 0", 0x5eed_0002, &["!nfix 0"], 500, false)),
            spec(|| generated("nfix 2", 0x5eed_0003, &["!nfix 2"], 600, false)),
            spec(|| generated("fixdf off", 0x5eed_0004, &["!fixdf 0"], 500, false)),
            spec(|| generated("decode_all", 0x5eed_0005, &["!decode_all 1"], 700, false)),
            spec(|| {
                generated(
                    "decode_all, nfix 2",
                    0x5eed_0006,
                    &["!nfix 2", "!decode_all 1"],
                    500,
                    false,
                )
            }),
            spec(|| {
                generated(
                    "decode_all, nfix 0, fixdf off",
                    0x5eed_0007,
                    &["!nfix 0", "!decode_all 1", "!fixdf 0"],
                    300,
                    false,
                )
            }),
            spec(|| generated("verbatim, remote", 0x5eed_0008, &["!verbatim 1"], 500, true)),
            spec(|| generated("ingest, remote", 0x5eed_0009, &["!ingest 1"], 600, true)),
            spec(|| {
                generated(
                    "garbage ports, remote",
                    0x5eed_000a,
                    &["!garbage 1"],
                    600,
                    true,
                )
            }),
            spec(|| {
                generated(
                    "ingest, garbage, decode_all, remote",
                    0x5eed_000b,
                    &["!ingest 1", "!garbage 1", "!decode_all 1", "!verbatim 1"],
                    700,
                    true,
                )
            }),
        ]
    }

    /// The extended squitter families, in each configuration.
    fn es_scenarios() -> Vec<Spec> {
        vec![
            spec(|| generated_es("es", 0x5eed_0101, &[], 3000, false)),
            spec(|| {
                generated_es(
                    "es, decode_all",
                    0x5eed_0102,
                    &["!decode_all 1"],
                    2500,
                    false,
                )
            }),
            spec(|| generated_es("es, nfix 2", 0x5eed_0103, &["!nfix 2"], 2500, false)),
            spec(|| {
                generated_es(
                    "es, nfix 0",
                    0x5eed_0104,
                    &["!nfix 0", "!decode_all 1"],
                    1500,
                    false,
                )
            }),
            spec(|| {
                generated_es(
                    "es, fixdf off, config changes",
                    0x5eed_0105,
                    &["!fixdf 0"],
                    3000,
                    false,
                )
            }),
            spec(|| generated_es("es, remote", 0x5eed_0106, &["!verbatim 1"], 3000, true)),
            spec(|| {
                generated_es(
                    "es, ingest, garbage, decode_all, remote",
                    0x5eed_0107,
                    &["!ingest 1", "!garbage 1", "!decode_all 1"],
                    3000,
                    true,
                )
            }),
        ]
    }

    /// The scripted sweeps of one field at a time.
    fn sweep_scenarios() -> Vec<Spec> {
        vec![
            spec(sweep_type_codes),
            spec(sweep_surface),
            spec(|| sweep_altitude("sweep: altitude, TC 11, airborne", DF17_AIRBORNE, 11, 1)),
            spec(|| sweep_altitude("sweep: altitude, TC 21, airborne", DF17_AIRBORNE, 21, 1)),
            spec(|| sweep_altitude("sweep: altitude, TC 16, on the ground", DF17_GROUND, 16, 3)),
            spec(sweep_cpr_filter),
            spec(sweep_velocity_other),
            spec(sweep_identification),
            spec(sweep_status),
            spec(sweep_target),
            spec(sweep_opstatus),
            spec(|| sweep_velocity_random("sweep: velocity, subtype 1, random", 1, 0x7c_0101)),
            spec(|| sweep_velocity_random("sweep: velocity, subtype 2, random", 2, 0x7c_0102)),
        ]
    }

    /// The dense ground velocity grids: every raw component of the grid
    /// against every other, four sign combinations, split by the east-west
    /// value so each chunk's output is a few tens of megabytes.
    fn velocity_grid_scenarios() -> Vec<Spec> {
        let mut specs: Vec<Spec> = Vec::new();
        let values = components(VELOCITY_GRID_STEP);
        for (subtype, names) in [
            (1_u64, "sweep: velocity grid, subtype 1"),
            (2, "sweep: velocity grid, subtype 2"),
        ] {
            for chunk in values.chunks(VELOCITY_GRID_CHUNK) {
                let chunk = chunk.to_vec();
                let all = values.clone();
                specs.push(spec(move || {
                    sweep_velocity_grid(names, subtype, &chunk, &all)
                }));
            }
        }
        specs
    }

    /// Every Mode A/C code, in eight chunks.
    fn mode_a_scenarios() -> Vec<Spec> {
        let mut specs: Vec<Spec> = Vec::new();
        for (index, from) in (0..0x1_0000_u32).step_by(0x2000).enumerate() {
            let name = [
                "sweep: Mode A/C 0",
                "sweep: Mode A/C 1",
                "sweep: Mode A/C 2",
                "sweep: Mode A/C 3",
                "sweep: Mode A/C 4",
                "sweep: Mode A/C 5",
                "sweep: Mode A/C 6",
                "sweep: Mode A/C 7",
            ][index];
            specs.push(spec(move || sweep_mode_a(name, from, from + 0x2000)));
        }
        specs
    }

    /// The spacing of the raw ground velocity components in the dense grid;
    /// the grid also holds the ends and the first few values. A step of 7 is
    /// the grid of every seventh value of -1023..1023 on both axes.
    const VELOCITY_GRID_STEP: usize = 7;

    /// How many east-west components one grid scenario holds.
    const VELOCITY_GRID_CHUNK: usize = 6;

    /// The first differing line of two blocks.
    pub(crate) fn first_difference(c: &[u8], rust: &[u8]) -> String {
        let c = String::from_utf8_lossy(c);
        let rust = String::from_utf8_lossy(rust);
        for (number, (c_line, rust_line)) in c.lines().zip(rust.lines()).enumerate() {
            if c_line != rust_line {
                return format!("line {}: C {c_line:?}, Rust {rust_line:?}", number + 1);
            }
        }
        format!(
            "C has {} lines, Rust has {}",
            c.lines().count(),
            rust.lines().count()
        )
    }

    /// The value of the first `key=` line of a block, or of its `score`/`result`
    /// line for the two keys that are not `name=value`.
    pub(crate) fn field<'a>(block: &'a [u8], key: &str) -> Option<&'a str> {
        std::str::from_utf8(block)
            .ok()?
            .lines()
            .find_map(|line| line.strip_prefix(key))
    }

    /// Splits `decode_dump` output into blocks: each ends with a blank line.
    pub(crate) fn blocks(output: &[u8]) -> Vec<&[u8]> {
        let mut blocks = Vec::new();
        let mut rest = output;
        while !rest.is_empty() {
            let end = rest
                .windows(2)
                .position(|pair| pair == b"\n\n")
                .map_or(rest.len(), |at| at + 2);
            let (block, tail) = rest.split_at(end);
            blocks.push(block);
            rest = tail;
        }
        blocks
    }

    /// The fields whose values the coverage tally counts.
    const TALLIED: &[&str] = &[
        "msgtype",
        "metype",
        "mesub",
        "addrtype",
        "source",
        "cpr_type",
        "heading_type",
        "airground",
        "commb_format",
        "correctedbits",
        "garbage",
        "emergency",
        "category",
        "nav.heading_type",
        "nav.altitude_source",
        "nav.modes",
        "accuracy.sil_type",
        "opstatus.version",
        "opstatus.tah",
        "opstatus.hrd",
        "alt_q_bit",
        "squawk_valid",
        "acas_ra_valid",
        "callsign_valid",
        "category_valid",
        "gs_valid",
        "heading_valid",
        "cpr_valid",
        "cpr_odd",
        "baro_alt_valid",
        "geom_alt_valid",
        "baro_rate_valid",
        "geom_rate_valid",
        "geom_delta_valid",
        "ias_valid",
        "tas_valid",
        "emergency_valid",
        "spi",
        "alert",
        "opstatus.valid",
        "opstatus.cc_lw_valid",
        "opstatus.cc_tc",
        "nav.modes_valid",
        "nav.qnh_valid",
        "nav.heading_valid",
        "nav.mcp_altitude_valid",
        "nav.fms_altitude_valid",
        "accuracy.nac_p_valid",
        "accuracy.nac_v_valid",
        "accuracy.nic_a_valid",
        "accuracy.nic_b_valid",
        "accuracy.nic_c_valid",
        "accuracy.nic_baro_valid",
        "accuracy.gva_valid",
        "accuracy.sda_valid",
        "accuracy.sil",
        "geom_delta",
        "gs.v0",
        "baro_alt_unit",
        "squawkDec",
    ];

    /// How many C blocks had each tallied `name=value`, plus the `result`
    /// lines, the Mode A/C blocks, and the total of the `cpr_filtered` counts
    /// the scenarios ended with (the counter only grows within a scenario).
    #[derive(Default)]
    pub(crate) struct Coverage {
        counts: HashMap<String, usize>,
        cpr_filtered_total: u64,
    }

    impl Coverage {
        fn tally(&mut self, block: &[u8]) {
            let text = String::from_utf8_lossy(block);
            for line in text.lines() {
                if line == "modeac" {
                    *self.counts.entry("modeac".to_owned()).or_default() += 1;
                } else if let Some(result) = line.strip_prefix("result ") {
                    *self.counts.entry(format!("result {result}")).or_default() += 1;
                } else if let Some(count) = line.strip_prefix("cpr_filtered=") {
                    self.cpr_filtered_total =
                        self.cpr_filtered_total.max(count.parse().unwrap_or(0));
                } else if let Some((key, value)) = line.split_once('=')
                    && TALLIED.contains(&key)
                {
                    *self.counts.entry(format!("{key}={value}")).or_default() += 1;
                }
            }
        }

        pub(crate) fn add(&mut self, other: Self) {
            for (key, count) in other.counts {
                *self.counts.entry(key).or_default() += count;
            }
            self.cpr_filtered_total += other.cpr_filtered_total;
        }

        fn count(&self, key: &str) -> usize {
            self.counts.get(key).copied().unwrap_or(0)
        }
    }

    /// What comparing one scenario with `decode_dump` found.
    pub(crate) struct Outcome {
        pub(crate) frames: usize,
        pub(crate) coverage: Coverage,
        pub(crate) mismatches: usize,
        pub(crate) summary: String,
    }

    /// Runs `decode_dump` over a scenario's input and compares block by block;
    /// `already_reported` is how many mismatches earlier scenarios described.
    pub(crate) fn compare_scenario(
        program: &Path,
        workdir: &Path,
        scenario: Scenario,
        already_reported: usize,
    ) -> Outcome {
        let Scenario {
            name,
            input,
            blocks: rust_blocks,
            frames,
        } = scenario;
        let mut invocation = Invocation::new(Vec::new(), workdir.to_path_buf());
        invocation.stdin = Some(input.into_bytes());
        invocation.timeout = Duration::from_secs(300);
        let capture = run(program, &invocation).expect("running decode_dump");
        assert!(
            capture.exit_status.success(),
            "decode_dump exit status for {name}: {:?}",
            capture.exit_status
        );

        let c_blocks = blocks(&capture.stdout);
        let rust_blocks = blocks(&rust_blocks);
        assert_eq!(c_blocks.len(), frames, "{name}: one C block per frame");
        assert_eq!(
            rust_blocks.len(),
            frames,
            "{name}: one Rust block per frame"
        );

        let mut coverage = Coverage::default();
        let mut mismatches = 0_usize;
        for (index, (c_block, rust_block)) in c_blocks.iter().zip(&rust_blocks).enumerate() {
            coverage.tally(c_block);
            if c_block != rust_block {
                mismatches += 1;
                if already_reported + mismatches <= REPORTED_MISMATCHES {
                    let frame = field(c_block, "frame ").unwrap_or("");
                    eprintln!(
                        "MISMATCH in {name}, block {index} (frame {frame}): {}",
                        first_difference(c_block, rust_block)
                    );
                }
            }
        }
        Outcome {
            frames,
            coverage,
            mismatches,
            summary: format!("{name}: {frames} frames, {mismatches} mismatches"),
        }
    }

    impl Coverage {
        /// Asserts that `key` was reached at least `at_least` times.
        fn reached(&self, key: &str, at_least: usize) {
            let count = self.count(key);
            eprintln!("  reached {key}: {count}");
            assert!(count >= at_least, "{key} reached only {count} times");
        }

        /// Asserts the same of every `prefix` + value.
        fn reached_all<const N: usize>(&self, prefix: &str, values: [&str; N], at_least: usize) {
            for value in values {
                self.reached(&format!("{prefix}{value}"), at_least);
            }
        }
    }

    /// Asserts that the scenarios still reach every path they are there to
    /// compare.
    pub(crate) fn assert_coverage(coverage: &Coverage) {
        assert_frame_coverage(coverage);
        assert_mode_a_coverage(coverage);
        assert_message_coverage(coverage);
        assert_position_coverage(coverage);
        assert_velocity_coverage(coverage);
        assert_status_coverage(coverage);
    }

    /// The frame-level decode.
    fn assert_frame_coverage(coverage: &Coverage) {
        coverage.reached_all("result ", ["0", "-1", "-2"], 200);
        coverage.reached_all(
            "msgtype=",
            ["0", "4", "5", "11", "16", "17", "18", "20", "21"],
            40,
        );
        coverage.reached_all(
            "msgtype=",
            ["24", "25", "26", "27", "28", "29", "30", "31"],
            1,
        );
        coverage.reached("correctedbits=1", 100);
        coverage.reached("correctedbits=2", 5);
        coverage.reached("garbage=1", 40);
        coverage.reached("source=4", 20); // SOURCE_MLAT
        coverage.reached("source=3", 20); // SOURCE_SBS
        coverage.reached("source=7", 100); // SOURCE_MODE_S_CHECKED
        coverage.reached("source=11", 20); // SOURCE_ADSB
        coverage.reached("acas_ra_valid=1", 5);
        coverage.reached_all("commb_format=", ["2", "5"], 5);
    }

    /// Mode A/C: every code, so every spi/squawk/altitude outcome.
    fn assert_mode_a_coverage(coverage: &Coverage) {
        coverage.reached("modeac", 65536);
        coverage.reached("msgtype=77", 65536);
        coverage.reached("source=2", 65536); // SOURCE_MODE_AC
        coverage.reached("addrtype=12", 65536); // ADDR_MODE_A
        coverage.reached("spi=1", 1000);
        coverage.reached("baro_alt_valid=1", 1000);
    }

    /// Every ME type code, the address types and sources DF18 sets, and
    /// identification.
    fn assert_message_coverage(coverage: &Coverage) {
        for metype in 0..32 {
            coverage.reached(&format!("metype={metype}"), 20);
        }
        coverage.reached_all(
            "addrtype=",
            ["1", "2", "3", "6", "8", "9", "10", "11", "13"],
            20,
        );
        coverage.reached_all("source=", ["8", "9", "10"], 20); // TISB, ADSR, NT
        coverage.reached_all("category=", ["160", "167", "176", "192", "208"], 5);
        coverage.reached("callsign_valid=1", 1000);
        coverage.reached("category_valid=1", 1000);
    }

    /// Surface and airborne positions.
    fn assert_position_coverage(coverage: &Coverage) {
        coverage.reached("cpr_type=1", 500);
        coverage.reached("cpr_type=2", 5000);
        coverage.reached("cpr_odd=1", 1000);
        coverage.reached("gs_valid=1", 5000);
        coverage.reached("airground=1", 500);
        coverage.reached("baro_alt_valid=1", 5000);
        coverage.reached("geom_alt_valid=1", 2000);
        coverage.reached("alt_q_bit=1", 2000);
        coverage.reached("alert=1", 100);
        coverage.reached("accuracy.nic_b_valid=1", 1000);
        assert!(
            coverage.cpr_filtered_total >= 100,
            "the CPR filter counted only {}",
            coverage.cpr_filtered_total
        );
    }

    /// Airborne velocity.
    fn assert_velocity_coverage(coverage: &Coverage) {
        coverage.reached_all("heading_type=", ["1", "4", "5"], 500);
        for flag in [
            "heading_valid",
            "baro_rate_valid",
            "geom_rate_valid",
            "geom_delta_valid",
            "ias_valid",
            "tas_valid",
            "accuracy.nac_v_valid",
        ] {
            coverage.reached(&format!("{flag}=1"), 1000);
        }
        coverage.reached_all("mesub=", ["1", "2", "3", "4"], 500);
    }

    /// The test message, aircraft status, target state, and operational
    /// status.
    fn assert_status_coverage(coverage: &Coverage) {
        coverage.reached("squawk_valid=1", 10_000);
        coverage.reached("emergency_valid=1", 1000);
        coverage.reached_all("emergency=", ["0", "1", "2", "3", "4", "5", "6", "7"], 20);
        coverage.reached_all("nav.altitude_source=", ["2", "3", "4"], 50);
        for flag in [
            "nav.modes_valid",
            "nav.qnh_valid",
            "nav.heading_valid",
            "nav.mcp_altitude_valid",
            "nav.fms_altitude_valid",
            "accuracy.nac_p_valid",
            "accuracy.nic_baro_valid",
            "accuracy.gva_valid",
            "accuracy.sda_valid",
            "accuracy.nic_a_valid",
            "accuracy.nic_c_valid",
            "opstatus.valid",
            "opstatus.cc_lw_valid",
        ] {
            coverage.reached(&format!("{flag}=1"), 100);
        }
        coverage.reached_all("nav.modes=", ["1", "2", "4", "8", "16", "32"], 5);
        coverage.reached_all(
            "opstatus.version=",
            ["0", "1", "2", "3", "4", "5", "6", "7"],
            20,
        );
        coverage.reached_all("accuracy.sil_type=", ["1", "2", "3"], 50);
        coverage.reached_all("opstatus.hrd=", ["2", "3"], 50);
        coverage.reached_all("opstatus.tah=", ["1", "2", "3"], 20);
        coverage.reached_all("opstatus.cc_tc=", ["0", "1", "2", "3"], 20);
    }
}

/// How many `decode_dump` runs go at once: each holds a scenario's output
/// (tens of megabytes) on both sides.
const MAX_WORKERS: usize = 4;

#[test]
fn decode_matches_the_c_reference() {
    let harness = match Harness::from_env() {
        Ok(harness) => harness,
        Err(err) => {
            eprintln!(
                "skipping: OXIDE1090_READSB_HARNESS is not usable ({err}); \
                 enter the Nix dev shell (`direnv allow` / `nix develop`) to run this test"
            );
            return;
        }
    };
    let program = harness
        .program("decode_dump")
        .expect("locating decode_dump");

    let workdir =
        std::env::temp_dir().join(format!("oxide1090-modes-df-smoke-{}", std::process::id()));
    fs::create_dir_all(&workdir).expect("creating a scratch workdir for decode_dump");

    // The scenarios are independent `decode_dump` runs, so they are spread
    // over a few threads; the results are merged in scenario order.
    let specs = scenarios();
    let next = AtomicUsize::new(0);
    let outcomes = Mutex::new(Vec::new());
    let workers = std::thread::available_parallelism()
        .map_or(1, usize::from)
        .min(MAX_WORKERS);
    std::thread::scope(|scope| {
        for _ in 0..workers {
            scope.spawn(|| {
                loop {
                    let index = next.fetch_add(1, Ordering::Relaxed);
                    let Some(build) = specs.get(index) else {
                        break;
                    };
                    let outcome = compare_scenario(&program, &workdir, build(), 0);
                    outcomes
                        .lock()
                        .expect("a worker panicked")
                        .push((index, outcome));
                }
            });
        }
    });
    let mut outcomes = outcomes.into_inner().expect("a worker panicked");
    outcomes.sort_by_key(|(index, _)| *index);

    let mut coverage = Coverage::default();
    let mut frames = 0_usize;
    let mut mismatches = 0_usize;
    for (_, outcome) in outcomes {
        eprintln!("  {}", outcome.summary);
        coverage.add(outcome.coverage);
        frames += outcome.frames;
        mismatches += outcome.mismatches;
    }
    fs::remove_dir_all(&workdir).expect("removing the scratch workdir");

    eprintln!("df_smoke: {frames} frames compared, {mismatches} mismatches");
    assert_eq!(
        mismatches, 0,
        "{mismatches} blocks differ from the C reference"
    );
    assert!(frames >= 150_000, "the scenarios shrank to {frames} frames");
    assert_coverage(&coverage);
}
