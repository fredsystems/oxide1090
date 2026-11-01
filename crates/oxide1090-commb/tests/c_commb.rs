// Copyright (C) 2026 Fred Clausen
// SPDX-License-Identifier: GPL-3.0-or-later

//! Compares `decode_comm_b` and `candidate_scores` against the C reference's
//! `decodeCommB`, using the harness's `commb_dump` program (see
//! `harness/README.md`).
//!
//! One `commb_dump` process reads every case from stdin. For each case the
//! test builds the same message in Rust (as `commb_dump.c` does: message type
//! 20, the payload in `msg[4..11]` and `mb`, then `dr`, `correctedbits`, and
//! the DF20 altitude), decodes it, renders the block `commb_dump` prints
//! (`mb`, `format`, nine `score` lines, and the full field dump through
//! `render_fields`), and compares the two blocks byte for byte. Floats are
//! compared as `%a` hex floats, so the comparison is bit-exact.
//!
//! The cases are deterministic (an in-test xorshift64 with a fixed seed): 200,000
//! uniformly random payloads, then structured payloads per BDS register whose
//! status bits, ranges, and edge values are chosen to reach every branch of
//! every decoder.
//!
//! Skipped, not failed, when `OXIDE1090_READSB_HARNESS` is unset, so
//! `cargo test` outside the Nix dev shell still passes. The skip is reported
//! with `eprintln!`; an integration test under `tests/` is test code end to
//! end, so `clippy.toml`'s `allow-print-in-tests` applies.

use std::fs;
use std::time::Duration;

use oxide1090_difftest::{Harness, Invocation, run};

use support::{RANDOM_CASES, REPORTED_MISMATCHES, all_cases, first_difference, render_block};

/// Case generation and rendering. Helpers live in a `cfg(test)` module so the
/// test-code allowances of `clippy.toml` (`expect`, indexing) apply to them.
#[cfg(test)]
mod support {
    use std::fmt::Write as _;

    use oxide1090_commb::{candidate_scores, decode_comm_b};
    use oxide1090_modes_message::c_dump::render_fields;
    use oxide1090_modes_message::{AltitudeUnit, ModesMessage};

    /// The nine candidates' names, in `commb_dump`'s `score` line order.
    const CANDIDATE_NAMES: [&str; 9] = [
        "Empty", "BDS10", "BDS20", "BDS30", "BDS17", "BDS40", "BDS50", "BDS60", "BDS44",
    ];

    /// Uniformly random payloads.
    pub(crate) const RANDOM_CASES: usize = 200_000;

    /// Structured payloads per generator: BDS 1,0, 1,7, 2,0, 3,0, 4,0, 4,4,
    /// 5,0, 6,0, the dual 5,0 / 6,0 generator, and BDS 5,0 once more (its
    /// turn-rate check has the most branches). Each generator also gets a
    /// fifth as many variants with one or two bits flipped.
    const STRUCTURED_PER_REGISTER: usize = 5_000;

    /// How many mismatching cases to describe before stopping the report.
    pub(crate) const REPORTED_MISMATCHES: usize = 5;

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

        /// Uniform in `low..=high`.
        fn between(&mut self, low: u32, high: u32) -> u32 {
            low + self.below(high - low + 1)
        }

        /// True with probability `percent`/100.
        fn chance(&mut self, percent: u32) -> bool {
            self.below(100) < percent
        }

        fn pick(&mut self, values: &[u32]) -> u32 {
            values[usize::try_from(self.below(u32::try_from(values.len()).expect("small")))
                .expect("small")]
        }

        /// One of `edges` half the time, otherwise uniform over `bits` bits.
        fn edge_or_random(&mut self, bits: u32, edges: &[u32]) -> u32 {
            if self.chance(50) {
                self.pick(edges)
            } else {
                self.below(1 << bits)
            }
        }
    }

    /// One request line's worth of input.
    #[derive(Clone, Debug)]
    pub(crate) struct Case {
        mb: [u8; 7],
        dr: u32,
        corrected: i32,
        alt_valid: bool,
        alt: i32,
        meters: bool,
    }

    impl Case {
        pub(crate) fn line(&self) -> String {
            let mut line = String::new();
            for byte in self.mb {
                write!(line, "{byte:02x}").expect("writing to a String");
            }
            write!(
                line,
                " {} {} {} {} {}",
                self.dr,
                self.corrected,
                u8::from(self.alt_valid),
                self.alt,
                u8::from(self.meters)
            )
            .expect("writing to a String");
            line
        }

        /// The message `commb_dump.c` builds from the request.
        fn message(&self) -> ModesMessage {
            let mut msg = [0; 14];
            msg[4..11].copy_from_slice(&self.mb);
            ModesMessage {
                msgtype: 20,
                msg,
                mb: self.mb,
                dr: self.dr,
                correctedbits: self.corrected,
                baro_alt_valid: self.alt_valid,
                baro_alt: self.alt,
                baro_alt_unit: if self.meters {
                    AltitudeUnit::Meters
                } else {
                    AltitudeUnit::Feet
                },
                ..ModesMessage::default()
            }
        }
    }

    /// Writes `value` into bits `first..=last` (1-based, MSB first) of `mb`.
    fn put(mb: &mut [u8; 7], first: u32, last: u32, value: u32) {
        let width = last - first + 1;
        for offset in 0..width {
            let position = first - 1 + offset;
            let byte = usize::try_from(position / 8).expect("small");
            let shift = 7 - position % 8;
            let wanted = u8::try_from((value >> (width - 1 - offset)) & 1).expect("one bit");
            mb[byte] = (mb[byte] & !(1 << shift)) | (wanted << shift);
        }
    }

    fn random_bytes(rng: &mut Rng) -> [u8; 7] {
        let word = rng.next().to_be_bytes();
        [
            word[0], word[1], word[2], word[3], word[4], word[5], word[6],
        ]
    }

    /// A request around `mb`: usually DR 0, no corrected bits, and a DF20 altitude
    /// that is valid about half the time.
    fn wrap(rng: &mut Rng, mb: [u8; 7]) -> Case {
        let dr = if rng.chance(95) {
            0
        } else {
            rng.between(1, 31)
        };
        let corrected = if rng.chance(95) {
            0
        } else {
            i32::try_from(rng.between(1, 3)).expect("small")
        };
        let alt_valid = rng.chance(55);
        let alt = match rng.below(8) {
            0 => {
                i32::try_from(rng.pick(&[0, 1, 1500, 1499, 59_999, 60_000, 35_000, 36_089, 36_090]))
                    .expect("small")
            }
            1 => -i32::try_from(rng.pick(&[0, 1, 1500, 1499, 1501, 2000])).expect("small"),
            2 => i32::try_from(rng.below(200_000)).expect("small") - 100_000,
            _ => i32::try_from(rng.below(65_000)).expect("small") - 2_000,
        };
        Case {
            mb,
            dr,
            corrected,
            alt_valid,
            alt,
            meters: rng.chance(15),
        }
    }

    fn random_case(rng: &mut Rng) -> Case {
        let mut mb = random_bytes(rng);
        // Uniform bytes almost never carry a BDS identifier, so give some of them one.
        match rng.below(10) {
            0 => mb[0] = 0x10,
            1 => mb[0] = 0x20,
            2 => mb[0] = 0x30,
            3 => mb = [0; 7],
            _ => {}
        }
        wrap(rng, mb)
    }

    /// The 6-bit AIS codes for `A-Z`, `-./0-9`, space, and `@`.
    fn valid_callsign_code(rng: &mut Rng) -> u32 {
        match rng.below(4) {
            0 => rng.between(1, 26),
            1 => rng.between(45, 57),
            2 => 32,
            _ => rng.pick(&[0, 32, 1, 26, 45, 57]),
        }
    }

    fn bds10(rng: &mut Rng) -> [u8; 7] {
        let mut mb = random_bytes(rng);
        mb[0] = 0x10;
        if rng.chance(85) {
            put(&mut mb, 10, 14, 0);
        }
        mb
    }

    fn bds17(rng: &mut Rng) -> [u8; 7] {
        let mut mb = [0; 7];
        // Bits 1-6: extended squitter capability.
        match rng.below(4) {
            0 => put(&mut mb, 1, 5, 0b11111),
            1 => {}
            _ => put(&mut mb, 1, 6, rng.below(64)),
        }
        if rng.chance(50) {
            put(&mut mb, 6, 6, 1);
        }
        put(&mut mb, 7, 7, u32::from(rng.chance(70)));
        // Bits 9, 16, and 24: vertical intent and track/turn, heading/speed.
        match rng.below(3) {
            0 => {
                put(&mut mb, 9, 9, 1);
                put(&mut mb, 16, 16, 1);
                put(&mut mb, 24, 24, 1);
            }
            1 => {}
            _ => {
                put(&mut mb, 9, 9, rng.below(2));
                put(&mut mb, 16, 16, rng.below(2));
                put(&mut mb, 24, 24, rng.below(2));
            }
        }
        for bit in [10, 11, 12, 13, 14, 20, 21, 22] {
            put(&mut mb, bit, bit, u32::from(rng.chance(10)));
        }
        put(&mut mb, 8, 8, rng.below(2));
        for bit in [15, 17, 18, 19, 23] {
            put(&mut mb, bit, bit, u32::from(rng.chance(30)));
        }
        if rng.chance(5) {
            let bit = rng.between(25, 56);
            put(&mut mb, bit, bit, 1);
        }
        mb
    }

    fn bds20(rng: &mut Rng) -> [u8; 7] {
        let mut mb = [0; 7];
        mb[0] = 0x20;
        for index in 0..8 {
            let first = 9 + 6 * index;
            let code = if rng.chance(93) {
                valid_callsign_code(rng)
            } else {
                rng.below(64)
            };
            put(&mut mb, first, first + 5, code);
        }
        mb
    }

    fn bds30(rng: &mut Rng) -> [u8; 7] {
        let mut mb = random_bytes(rng);
        mb[0] = 0x30;
        mb
    }

    fn bds40(rng: &mut Rng) -> [u8; 7] {
        let mut mb = [0; 7];
        for (status, first, last) in [(1, 2, 13), (14, 15, 26)] {
            if rng.chance(60) {
                put(&mut mb, status, status, 1);
                let raw = rng.edge_or_random(12, &[0, 1, 62, 63, 64, 1875, 3124, 3125, 3126, 4095]);
                put(
                    &mut mb,
                    first,
                    last,
                    if rng.chance(75) {
                        rng.between(63, 3125)
                    } else {
                        raw
                    },
                );
            } else if rng.chance(10) {
                put(&mut mb, first, last, rng.below(4096));
            }
        }
        if rng.chance(60) {
            put(&mut mb, 27, 27, 1);
            let raw =
                rng.edge_or_random(12, &[0, 1, 999, 1000, 1001, 2132, 2999, 3000, 3001, 4095]);
            put(
                &mut mb,
                28,
                39,
                if rng.chance(75) {
                    rng.between(1000, 3000)
                } else {
                    raw
                },
            );
        } else if rng.chance(10) {
            put(&mut mb, 28, 39, rng.below(4096));
        }
        if rng.chance(5) {
            put(&mut mb, 40, 47, rng.between(1, 255));
        }
        put(&mut mb, 48, 48, u32::from(rng.chance(55)));
        if rng.chance(85) || mb[5] & 1 == 1 {
            put(&mut mb, 49, 51, rng.below(8));
        }
        if rng.chance(5) {
            put(&mut mb, 52, 53, rng.between(1, 3));
        }
        put(&mut mb, 54, 54, u32::from(rng.chance(55)));
        put(&mut mb, 55, 56, rng.below(4));
        mb
    }

    /// A positive-or-negative 9-bit value in "sign, raw" form whose scaled
    /// magnitude is plausible (`limit` is the largest plausible positive raw).
    fn signed_raw(rng: &mut Rng, limit: u32) -> (u32, u32) {
        match rng.below(4) {
            0 => (0, rng.between(0, limit)),
            1 => (1, rng.between(511 - limit, 511)),
            _ => (rng.below(2), rng.below(512)),
        }
    }

    fn bds50(rng: &mut Rng) -> [u8; 7] {
        let mut mb = [0; 7];
        for status in [1, 12, 24, 46] {
            put(&mut mb, status, status, u32::from(rng.chance(93)));
        }
        // Roll: raw 227 is the last positive raw below 40 degrees, and the signed
        // range [-40, 40) is `raw >= 285` with the sign set.
        let (sign, raw) = match rng.below(4) {
            0 => (0, rng.between(0, 228)),
            1 => (1, rng.between(284, 511)),
            2 => (rng.below(2), rng.pick(&[0, 227, 228, 284, 285, 511])),
            _ => (rng.below(2), rng.below(512)),
        };
        put(&mut mb, 2, 2, sign);
        put(&mut mb, 3, 11, raw);
        put(&mut mb, 13, 13, rng.below(2));
        put(&mut mb, 14, 23, rng.below(1024));
        for (first, last) in [(25, 34), (47, 56)] {
            let value = if rng.chance(75) {
                rng.between(25, 350)
            } else {
                rng.edge_or_random(10, &[0, 24, 25, 26, 349, 350, 351, 1023])
            };
            put(&mut mb, first, last, value);
        }
        if rng.chance(75) {
            put(&mut mb, 35, 35, 1);
        }
        let (sign, raw) = signed_raw(rng, 320);
        if mb[4] & 0x20 != 0 || rng.chance(15) {
            put(&mut mb, 36, 36, sign);
            put(&mut mb, 37, 45, raw);
        }
        mb
    }

    fn bds60(rng: &mut Rng) -> [u8; 7] {
        let mut mb = [0; 7];
        for status in [1, 13, 24] {
            put(&mut mb, status, status, u32::from(rng.chance(93)));
        }
        put(&mut mb, 2, 2, rng.below(2));
        put(&mut mb, 3, 12, rng.below(1024));
        let ias = if rng.chance(75) {
            rng.between(50, 700)
        } else {
            rng.edge_or_random(10, &[0, 49, 50, 51, 699, 700, 701, 1023])
        };
        put(&mut mb, 14, 23, ias);
        let mach = if rng.chance(75) {
            rng.between(25, 225)
        } else {
            rng.edge_or_random(10, &[0, 24, 25, 26, 224, 225, 226, 1023])
        };
        put(&mut mb, 25, 34, mach);
        for (status, sign, first, last) in [(35, 36, 37, 45), (46, 47, 48, 56)] {
            let (sign_bit, raw) = signed_raw(rng, 187);
            let valid = rng.chance(60);
            put(&mut mb, status, status, u32::from(valid));
            if valid || rng.chance(10) {
                put(&mut mb, sign, sign, sign_bit);
                put(&mut mb, first, last, raw);
            }
        }
        mb
    }

    fn bds44(rng: &mut Rng) -> [u8; 7] {
        let mut mb = [0; 7];
        put(
            &mut mb,
            1,
            4,
            if rng.chance(90) {
                rng.below(7)
            } else {
                rng.below(16)
            },
        );
        // (status bit, first raw bit, last raw bit)
        for (status, first, last) in [(5, 6, 23), (35, 36, 46), (47, 48, 49), (50, 51, 56)] {
            let valid = rng.chance(60);
            put(&mut mb, status, status, u32::from(valid));
            if valid || rng.chance(8) {
                let width = last - first + 1;
                put(&mut mb, first, last, rng.below(1 << width));
            }
        }
        put(&mut mb, 24, 24, rng.below(2));
        let temperature = match rng.below(4) {
            0 => rng.between(0, 512),
            1 => rng.between(512, 1023),
            2 => rng.pick(&[0, 511, 512, 513, 1023]),
            _ => rng.below(1024),
        };
        put(&mut mb, 25, 34, temperature);
        mb
    }

    /// Payloads that can score as both BDS 5,0 and BDS 6,0, so a top tie
    /// (`Ambiguous`) is reached.
    fn dual_5060(rng: &mut Rng) -> [u8; 7] {
        let mut mb = [0; 7];
        for status in [1, 12, 13, 24, 46] {
            put(&mut mb, status, status, 1);
        }
        put(&mut mb, 35, 35, u32::from(rng.chance(85)));
        put(&mut mb, 2, 2, 0);
        put(&mut mb, 3, 12, rng.between(0, 455));
        put(&mut mb, 12, 12, 1);
        put(&mut mb, 14, 23, rng.between(50, 700));
        put(&mut mb, 25, 34, rng.between(25, 225));
        put(&mut mb, 36, 36, 0);
        put(&mut mb, 37, 45, rng.between(0, 187));
        put(&mut mb, 47, 56, rng.between(25, 187));
        mb
    }

    /// Payloads that are valid for every decoder's status gate, then have a few
    /// bits flipped, so near-miss rejections are reached.
    fn flipped(rng: &mut Rng, generator: fn(&mut Rng) -> [u8; 7]) -> [u8; 7] {
        let mut mb = generator(rng);
        for _ in 0..rng.between(1, 2) {
            let bit = rng.between(1, 56);
            let current = u32::from(
                mb[usize::try_from((bit - 1) / 8).expect("small")] >> (7 - (bit - 1) % 8) & 1,
            );
            put(&mut mb, bit, bit, current ^ 1);
        }
        mb
    }

    pub(crate) fn all_cases() -> Vec<Case> {
        let mut rng = Rng(0x9e37_79b9_7f4a_7c15);
        let mut cases = Vec::new();
        for _ in 0..RANDOM_CASES {
            cases.push(random_case(&mut rng));
        }
        // BDS 5,0 appears twice on purpose; see `STRUCTURED_PER_REGISTER`.
        let generators: [fn(&mut Rng) -> [u8; 7]; 10] = [
            bds10, bds17, bds20, bds30, bds40, bds44, bds50, bds60, dual_5060, bds50,
        ];
        for generator in generators {
            for _ in 0..STRUCTURED_PER_REGISTER {
                let mb = generator(&mut rng);
                cases.push(wrap(&mut rng, mb));
            }
            for _ in 0..STRUCTURED_PER_REGISTER / 5 {
                let mb = flipped(&mut rng, generator);
                cases.push(wrap(&mut rng, mb));
            }
        }
        cases
    }

    /// The block `commb_dump` prints for `case`.
    pub(crate) fn render_block(case: &Case) -> Vec<u8> {
        let mut mm = case.message();
        let scores = candidate_scores(&mm);
        let format = decode_comm_b(&mut mm);

        let mut out = String::new();
        out.push_str("mb ");
        for byte in case.mb {
            write!(out, "{byte:02x}").expect("writing to a String");
        }
        writeln!(out, "\nformat {}", format.as_c()).expect("writing to a String");
        for (name, score) in CANDIDATE_NAMES.iter().zip(scores) {
            writeln!(out, "score {name} {score}").expect("writing to a String");
        }
        let mut bytes = out.into_bytes();
        render_fields(&mm, &mut bytes);
        bytes.push(b'\n');
        bytes
    }

    /// The first line on which two blocks differ.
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
}

#[test]
fn comm_b_matches_the_c_reference() {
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
    let program = harness.program("commb_dump").expect("locating commb_dump");

    let cases = all_cases();
    let mut input = String::new();
    for case in &cases {
        input.push_str(&case.line());
        input.push('\n');
    }

    let workdir =
        std::env::temp_dir().join(format!("oxide1090-commb-c-commb-{}", std::process::id()));
    fs::create_dir_all(&workdir).expect("creating a scratch workdir for commb_dump");
    let mut invocation = Invocation::new(Vec::new(), workdir.clone());
    invocation.stdin = Some(input.into_bytes());
    invocation.timeout = Duration::from_secs(600);
    let capture = run(&program, &invocation).expect("running commb_dump");
    fs::remove_dir_all(&workdir).expect("removing the scratch workdir");

    assert!(
        capture.exit_status.success(),
        "commb_dump exit status: {:?}",
        capture.exit_status
    );
    assert!(
        capture.stderr.is_empty(),
        "commb_dump wrote to stderr: {}",
        String::from_utf8_lossy(&capture.stderr)
    );

    // Blocks end with a blank line, and no block contains one.
    let mut blocks = Vec::new();
    let mut rest = capture.stdout.as_slice();
    while !rest.is_empty() {
        let end = rest
            .windows(2)
            .position(|pair| pair == b"\n\n")
            .map_or(rest.len(), |at| at + 2);
        let (block, tail) = rest.split_at(end);
        blocks.push(block);
        rest = tail;
    }
    assert_eq!(blocks.len(), cases.len(), "one block per case");

    let mut formats = [0_usize; 11];
    let mut mismatches = 0_usize;
    for (case, c_block) in cases.iter().zip(&blocks) {
        let rust_block = render_block(case);
        if let Some(format) = c_block
            .split(|&byte| byte == b'\n')
            .nth(1)
            .and_then(|line| line.strip_prefix(b"format "))
            .and_then(|digits| std::str::from_utf8(digits).ok())
            .and_then(|digits| digits.parse::<usize>().ok())
            && let Some(count) = formats.get_mut(format)
        {
            *count += 1;
        }
        if rust_block != *c_block {
            mismatches += 1;
            if mismatches <= REPORTED_MISMATCHES {
                eprintln!(
                    "MISMATCH for request {:?}: {}",
                    case.line(),
                    first_difference(c_block, &rust_block)
                );
            }
        }
    }

    eprintln!(
        "c_commb: {} cases ({} random), {} mismatches; formats by C value \
         (unknown, ambiguous, empty, datalink, gicb, ident, acas, intent, track-turn, heading-speed, met): {formats:?}",
        cases.len(),
        RANDOM_CASES,
        mismatches
    );
    assert_eq!(
        mismatches, 0,
        "{mismatches} cases differ from the C reference"
    );

    // The generators must reach every outcome, including a top tie.
    for (format, count) in formats.iter().enumerate() {
        assert!(*count >= 20, "format {format} reached only {count} times");
    }
}
