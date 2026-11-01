// Copyright (C) 2026 Fred Clausen
// SPDX-License-Identifier: GPL-3.0-or-later

//! A smoke-test differential of the frame-level decode against the C
//! reference's `decode_dump` harness (see `harness/README.md`), for the
//! downlink formats whose fields are already ported.
//!
//! The input is a set of scenarios, each an ordered `decode_dump` program: a
//! header of configuration directives (`!nfix`, `!fixdf`, `!decode_all`,
//! `!verbatim`, `!ingest`, `!garbage`), then frames interleaved with `!icao`,
//! `!expire`, `!remote`, and `!timestamp`. The order matters because decode
//! owns the ICAO filter. A small in-test interpreter of that directive
//! language drives `Decoder` the way `decode_dump.c` drives readsb, renders
//! every block in `decode_dump`'s format, and the test compares the blocks
//! byte for byte.
//!
//! The configuration directives appear only at the head of a scenario:
//! `Decoder` takes its configuration at construction, and the interpreter
//! rejects a later change instead of silently ignoring it.
//!
//! What is excluded, and why: the extended squitter sub-decoders arrive in
//! Task 03.9, so a frame that reaches them is not comparable yet. While a
//! scenario is generated, a frame that would reach the extended squitter
//! decoder (a DF17 or DF18 that gets past the CRC stage) is dropped, unless it
//! is a DF17 whose type code C's `decodeExtendedSquitter` does nothing with
//! (24 to 27 and 30). DF17 and DF18 frames rejected before that point stay,
//! and so do all the other formats. Mode A/C (2-byte) lines are not generated:
//! `decodeModeAMessage` is also Task 03.9.
//!
//! Skipped, not failed, when `OXIDE1090_READSB_HARNESS` is unset, so
//! `cargo test` outside the Nix dev shell still passes. The skip is reported
//! with `eprintln!`; an integration test under `tests/` is test code end to
//! end, so `clippy.toml`'s `allow-print-in-tests` applies.

use std::fs;

use oxide1090_difftest::Harness;

use support::{assert_coverage, compare_scenario, scenarios};

/// Scenario generation, the directive interpreter, and block rendering.
/// Helpers live in a `cfg(test)` module so the test-code allowances of
/// `clippy.toml` (`expect`, indexing) apply to them.
#[cfg(test)]
mod support {
    use std::fmt::Write as _;
    use std::path::Path;
    use std::time::Duration;

    use oxide1090_crc::{ErrorCorrection, MessageBits, modes_checksum};
    use oxide1090_difftest::{Invocation, run};
    use oxide1090_modes::{
        DecodeAll, DecodeConfig, DecodeStats, Decoder, FixDf, GarbagePorts, NetIngest, NetVerbatim,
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

    /// What applying one input line did.
    pub(crate) enum Applied {
        /// A directive, a comment, or a blank line.
        Nothing,
        /// A frame, with its rendered block.
        Block {
            /// The frame reached the extended squitter decoder and C's
            /// handling of it is not ported yet.
            unported_es: bool,
        },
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

        /// The decoder, for the generator to snapshot and restore.
        pub(crate) fn take_decoder(&self) -> Option<Decoder> {
            self.decoder.clone()
        }

        pub(crate) fn restore_decoder(&mut self, decoder: Option<Decoder>) {
            self.decoder = decoder;
        }

        /// Truncates the output and frame count to an earlier length.
        pub(crate) fn rewind_output(&mut self, len: usize) {
            self.out.truncate(len);
            self.frames -= 1;
        }

        fn error(&mut self, text: &str) {
            writeln!(StringSink(&mut self.out), "error {text}").expect("writing to a Vec");
        }

        /// Applies one input line.
        pub(crate) fn apply(&mut self, line: &str) -> Applied {
            let text = line.split('#').next().unwrap_or("");
            let text = text.trim_end_matches([' ', '\t', '\r', '\n']);
            let text = text.trim_start_matches([' ', '\t']);
            if text.is_empty() {
                return Applied::Nothing;
            }

            if let Some(directive) = text.strip_prefix('!') {
                if self.directive(directive).is_err() {
                    self.error(text);
                }
                return Applied::Nothing;
            }

            let Some(bytes) = parse_hex(text) else {
                self.error(text);
                return Applied::Nothing;
            };
            assert!(
                matches!(bytes.len(), 7 | 14),
                "unsupported frame length {} in {text:?}: Mode A/C is not ported yet",
                bytes.len()
            );
            self.frame(text, &bytes)
        }

        fn frame(&mut self, text: &str, bytes: &[u8]) -> Applied {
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

            let config = *decoder.config();
            let reached_es = matches!(mm.msgtype, 17 | 18)
                && (result.as_c() == 0 || config.decode_all == DecodeAll::Enabled);
            let es_is_a_no_op = mm.msgtype == 17 && matches!(mm.metype, 24..=27 | 30);

            render_block(text, score, &mm, self.stats, &mut self.out);
            self.frames += 1;
            Applied::Block {
                unported_es: reached_es && !es_is_a_no_op,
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
                    self.configure_before_start();
                    self.correction = match parse_unsigned(arg, 10).ok_or(())? {
                        0 => ErrorCorrection::Off,
                        1 => ErrorCorrection::OneBit,
                        2 => ErrorCorrection::TwoBit,
                        _ => return Err(()),
                    };
                }
                "fixdf" => {
                    self.configure_before_start();
                    self.config.fix_df = if parse_flag(arg)? {
                        FixDf::Enabled
                    } else {
                        FixDf::Disabled
                    };
                }
                "decode_all" => {
                    self.configure_before_start();
                    self.config.decode_all = if parse_flag(arg)? {
                        DecodeAll::Enabled
                    } else {
                        DecodeAll::Disabled
                    };
                }
                "verbatim" => {
                    self.configure_before_start();
                    self.config.net_verbatim = if parse_flag(arg)? {
                        NetVerbatim::Enabled
                    } else {
                        NetVerbatim::Disabled
                    };
                }
                "ingest" => {
                    self.configure_before_start();
                    self.config.net_ingest = if parse_flag(arg)? {
                        NetIngest::Enabled
                    } else {
                        NetIngest::Disabled
                    };
                }
                "garbage" => {
                    self.configure_before_start();
                    self.config.garbage_ports = if parse_flag(arg)? {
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

        fn configure_before_start(&self) {
            assert!(
                self.decoder.is_none(),
                "configuration directives must precede the first frame: `Decoder` is configured at construction"
            );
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

    /// One block in `decode_dump`'s format.
    fn render_block(
        text: &str,
        score: i32,
        mm: &ModesMessage,
        stats: DecodeStats,
        out: &mut Vec<u8>,
    ) {
        let mut head = String::new();
        writeln!(
            head,
            "frame {}\nscore {score}\nresult {}",
            text.to_ascii_lowercase(),
            mm.decode_result.as_c()
        )
        .expect("writing to a String");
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
        /// Frames the generator offered but dropped, as they reach the
        /// not-yet-ported extended squitter decoders.
        pub(crate) dropped: usize,
    }

    /// Builds a scenario's input line by line, dropping the frames that
    /// cannot be compared yet.
    struct Builder {
        rng: Rng,
        interp: Interpreter,
        lines: String,
        pool: Vec<u32>,
        dropped: usize,
    }

    impl Builder {
        fn new(seed: u64, header: &[&str]) -> Self {
            let mut builder = Self {
                rng: Rng(seed),
                interp: Interpreter::new(),
                lines: String::new(),
                pool: Vec::new(),
                dropped: 0,
            };
            for directive in header {
                builder.directive(directive);
            }
            builder.interp.start();
            builder
        }

        fn directive(&mut self, line: &str) {
            self.interp.apply(line);
            self.lines.push_str(line);
            self.lines.push('\n');
        }

        /// Offers a frame: kept unless it reaches the unported decoders, in
        /// which case the decoder is rolled back as if it was never seen.
        fn frame(&mut self, frame: &[u8]) {
            let mut hex = String::new();
            for byte in frame {
                write!(hex, "{byte:02x}").expect("writing to a String");
            }
            if self.rng.chance(30) {
                hex.make_ascii_uppercase();
            }
            let saved = self.interp.take_decoder();
            let out_len = self.interp.out.len();
            let applied = self.interp.apply(&hex);
            if matches!(applied, Applied::Block { unported_es: true }) {
                self.interp.restore_decoder(saved);
                self.interp.rewind_output(out_len);
                self.dropped += 1;
            } else {
                self.lines.push_str(&hex);
                self.lines.push('\n');
            }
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

        /// A DF17 or DF18, with an optional bit-error pattern.
        fn extended_squitter(&mut self) {
            let df = if self.rng.chance(75) { 17_u8 } else { 18 };
            let addr = self.sender();
            let [a, b, c] = address_bytes(addr);
            let tc = if self.rng.chance(40) {
                [24_u8, 25, 26, 27, 30][usize::try_from(self.rng.below(5)).expect("small")]
            } else {
                u8::try_from(self.rng.below(32)).expect("5 bits")
            };
            let mut body = vec![
                df << 3 | (self.rng.byte() & 7),
                a,
                b,
                c,
                tc << 3 | (self.rng.byte() & 7),
            ];
            body.extend((0..6).map(|_| self.rng.byte()));
            let mut frame = with_syndrome(&body, MessageBits::Long, 0);
            match self.rng.below(100) {
                0..=19 => {}
                20..=54 => self.damage(&mut frame, 1),
                55..=74 => self.damage(&mut frame, 2),
                75..=84 => self.damage(&mut frame, 3),
                85..=94 => {
                    // One bit of the format, which `fixDF17msgtype` may repair.
                    let bit = usize::try_from(self.rng.below(5)).expect("small");
                    flip(&mut frame, bit);
                }
                _ => {
                    // An error confined to the address bits.
                    let bit = 8 + usize::try_from(self.rng.below(24)).expect("small");
                    flip(&mut frame, bit);
                }
            }
            self.frame(&frame);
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

        fn run(&mut self, steps: usize, network: bool) {
            // Addresses in the DF18 range the garbage rule watches.
            self.pool.push(0x0089_9000 + self.rng.below(0x200));
            for _ in 0..steps {
                match self.rng.below(100) {
                    0..=3 => {
                        let addr = self.sender();
                        self.directive(&format!("!icao {addr:06x}"));
                        if self.pool.len() < 12 && !self.pool.contains(&addr) {
                            self.pool.push(addr);
                        }
                    }
                    4..=5 => self.directive("!expire"),
                    6..=9 if network => self.metadata(),
                    6..=9 => {}
                    10..=24 => self.all_call(),
                    25..=44 => self.short_address_parity(),
                    45..=57 => self.long_address_parity(),
                    58..=79 => self.extended_squitter(),
                    80..=89 => self.other_format(),
                    _ => self.degenerate(),
                }
            }
        }

        fn finish(self, name: &'static str) -> Scenario {
            let Self { lines, dropped, .. } = self;
            let mut check = Interpreter::new();
            for line in lines.lines() {
                check.apply(line);
            }
            Scenario {
                name,
                input: lines,
                frames: check.frames,
                blocks: check.out,
                dropped,
            }
        }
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

    /// Every scenario, in a fixed order.
    pub(crate) fn scenarios() -> Vec<Scenario> {
        vec![
            audit("audit", &[]),
            audit("audit, decode_all", &["!decode_all 1"]),
            generated("nfix 1", 0x5eed_0001, &[], 700, false),
            generated("nfix 0", 0x5eed_0002, &["!nfix 0"], 500, false),
            generated("nfix 2", 0x5eed_0003, &["!nfix 2"], 600, false),
            generated("fixdf off", 0x5eed_0004, &["!fixdf 0"], 500, false),
            generated("decode_all", 0x5eed_0005, &["!decode_all 1"], 700, false),
            generated(
                "decode_all, nfix 2",
                0x5eed_0006,
                &["!nfix 2", "!decode_all 1"],
                500,
                false,
            ),
            generated(
                "decode_all, nfix 0, fixdf off",
                0x5eed_0007,
                &["!nfix 0", "!decode_all 1", "!fixdf 0"],
                300,
                false,
            ),
            generated("verbatim, remote", 0x5eed_0008, &["!verbatim 1"], 500, true),
            generated("ingest, remote", 0x5eed_0009, &["!ingest 1"], 600, true),
            generated(
                "garbage ports, remote",
                0x5eed_000a,
                &["!garbage 1"],
                600,
                true,
            ),
            generated(
                "ingest, garbage, decode_all, remote",
                0x5eed_000b,
                &["!ingest 1", "!garbage 1", "!decode_all 1", "!verbatim 1"],
                700,
                true,
            ),
        ]
    }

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

    /// How many blocks have `key` equal to `value`.
    pub(crate) fn count_where(blocks: &[&[u8]], key: &str, value: &str) -> usize {
        blocks
            .iter()
            .filter(|block| field(block, key) == Some(value))
            .count()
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

    /// What comparing one scenario with `decode_dump` found.
    pub(crate) struct Outcome {
        /// The C blocks, for the coverage tally.
        pub(crate) c_blocks: Vec<Vec<u8>>,
        pub(crate) mismatches: usize,
        pub(crate) dropped: usize,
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
            dropped,
        } = scenario;
        let mut invocation = Invocation::new(Vec::new(), workdir.to_path_buf());
        invocation.stdin = Some(input.into_bytes());
        invocation.timeout = Duration::from_secs(120);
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

        let mut mismatches = 0_usize;
        for (index, (c_block, rust_block)) in c_blocks.iter().zip(&rust_blocks).enumerate() {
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
            c_blocks: c_blocks.iter().map(|block| block.to_vec()).collect(),
            mismatches,
            dropped,
            summary: format!("{name}: {frames} frames, {dropped} dropped, {mismatches} mismatches"),
        }
    }

    /// Asserts that the scenarios still reach every path they are there to
    /// compare.
    pub(crate) fn assert_coverage(c_blocks: &[Vec<u8>]) {
        let all: Vec<&[u8]> = c_blocks.iter().map(Vec::as_slice).collect();
        let reached = |key: &str, value: &str, at_least: usize| {
            let count = count_where(&all, key, value);
            eprintln!("  reached {key}{value}: {count}");
            assert!(count >= at_least, "{key}{value} reached only {count} times");
        };
        for result in ["0", "-1", "-2"] {
            reached("result ", result, 200);
        }
        for df in ["0", "4", "5", "11", "16", "17", "18", "20", "21"] {
            reached("msgtype=", df, 40);
        }
        for df in ["24", "25", "26", "27", "28", "29", "30", "31"] {
            reached("msgtype=", df, 1);
        }
        reached("correctedbits=", "1", 100);
        reached("correctedbits=", "2", 5);
        reached("garbage=", "1", 40);
        reached("source=", "4", 20); // SOURCE_MLAT
        reached("source=", "3", 20); // SOURCE_SBS
        reached("source=", "7", 100); // SOURCE_MODE_S_CHECKED
        reached("source=", "11", 20); // SOURCE_ADSB
        reached("alt_q_bit=", "1", 40);
        reached("squawk_valid=", "1", 40);
        reached("acas_ra_valid=", "1", 5);
        reached("addrtype=", "6", 20); // ADDR_OTHER
        for format in ["2", "5"] {
            reached("commb_format=", format, 5);
        }
    }
}

#[test]
fn frame_decode_matches_the_c_reference() {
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

    let mut c_blocks: Vec<Vec<u8>> = Vec::new();
    let mut dropped = 0_usize;
    let mut mismatches = 0_usize;
    let mut summary = Vec::new();
    for scenario in scenarios() {
        let outcome = compare_scenario(&program, &workdir, scenario, mismatches);
        c_blocks.extend(outcome.c_blocks);
        dropped += outcome.dropped;
        mismatches += outcome.mismatches;
        summary.push(outcome.summary);
    }
    fs::remove_dir_all(&workdir).expect("removing the scratch workdir");

    let frames = c_blocks.len();
    eprintln!(
        "df_smoke: {frames} frames compared ({dropped} more dropped as they reach the extended \
         squitter decoders), {mismatches} mismatches"
    );
    for line in &summary {
        eprintln!("  {line}");
    }
    assert_eq!(
        mismatches, 0,
        "{mismatches} blocks differ from the C reference"
    );
    assert!(frames >= 3000, "the scenarios shrank to {frames} frames");
    assert_coverage(&c_blocks);
}
