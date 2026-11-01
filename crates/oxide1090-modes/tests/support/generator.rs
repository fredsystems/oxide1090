// Copyright (C) 2026 Fred Clausen
// SPDX-License-Identifier: GPL-3.0-or-later

//! The deterministic generator of `decode_dump` programs.
//!
//! Every sequence is built from a fixed seed by an in-test xorshift64, so a
//! failure reproduces from the sequence's name alone. A sequence starts by
//! establishing addresses (DF11 with interrogator identifier 0 and clean
//! DF17), because decode only accepts the address-parity formats from
//! addresses it already knows; it then mixes:
//!
//! - every downlink format with a valid CRC, and with one- and two-bit errors
//!   (which change the address an address-parity frame names, or are repaired
//!   in a frame that carries it in clear);
//! - a bit error in the downlink format itself, for `fixdf`;
//! - extended squitters structured per type code and subtype;
//! - Comm-B payloads shaped like each register the inference scores (BDS 1,0,
//!   1,7, 2,0, 3,0, 4,0, 4,4, 5,0, 6,0), in DF20 frames whose altitude field is
//!   a valid barometric altitude, so the BDS 6,0 plausibility check runs;
//! - all-zero frames, 7-byte frames that carry a DF17, and Mode A/C values;
//! - `!expire` ticks and `!timestamp` / `!remote` changes.

use std::fmt::Write as _;

use oxide1090_crc::{MessageBits, modes_checksum};

use super::interp::parse_hex;
use super::runner::{Sequence, Spec};

/// `MAGIC_MLAT_TIMESTAMP` (readsb.h:356).
const MAGIC_MLAT_TIMESTAMP: u64 = 0xFF00_4D4C_4154;

/// xorshift64: deterministic, seeded, good enough for test input.
pub(crate) struct Rng(pub(crate) u64);

impl Rng {
    pub(crate) const fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }

    /// Uniform in `0..n` (`n > 0`).
    pub(crate) fn below(&mut self, n: u32) -> u32 {
        u32::try_from(self.next() % u64::from(n)).expect("below n fits u32")
    }

    pub(crate) fn byte(&mut self) -> u8 {
        u8::try_from(self.next() >> 56).expect("a byte")
    }

    pub(crate) fn chance(&mut self, percent: u32) -> bool {
        self.below(100) < percent
    }

    pub(crate) fn address(&mut self) -> u32 {
        u32::try_from(self.next() >> 40).expect("24 bits")
    }

    /// 56 random bits: a whole ME field.
    pub(crate) const fn me(&mut self) -> u64 {
        self.next() >> 8
    }

    /// Uniform in `low..=high`.
    pub(crate) fn between(&mut self, low: u32, high: u32) -> u32 {
        low + self.below(high - low + 1)
    }

    /// One of `edges` half the time, otherwise uniform over `bits` bits.
    fn edge_or_random(&mut self, bits: u32, edges: &[u32]) -> u32 {
        if self.chance(50) {
            self.pick(edges)
        } else {
            self.below(1 << bits)
        }
    }

    /// A random element of a non-empty slice.
    pub(crate) fn pick<T: Copy>(&mut self, items: &[T]) -> T {
        let index =
            usize::try_from(self.below(u32::try_from(items.len()).expect("small"))).expect("small");
        items[index]
    }
}

/// A frame of `body` plus three parity bytes giving CRC syndrome `syndrome`.
pub(crate) fn with_syndrome(body: &[u8], bits: MessageBits, syndrome: u32) -> Vec<u8> {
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

pub(crate) fn address_bytes(addr: u32) -> [u8; 3] {
    let [_, a, b, c] = addr.to_be_bytes();
    [a, b, c]
}

/// Writes `value` into bits `first..=last` (1-based, MSB first) of a Comm-B
/// payload.
fn put_mb(mb: &mut [u8; 7], first: u32, last: u32, value: u32) {
    let width = last - first + 1;
    for offset in 0..width {
        let position = first - 1 + offset;
        let byte = usize::try_from(position / 8).expect("small");
        let shift = 7 - position % 8;
        let wanted = u8::try_from((value >> (width - 1 - offset)) & 1).expect("one bit");
        mb[byte] = (mb[byte] & !(1 << shift)) | (wanted << shift);
    }
}

fn random_mb(rng: &mut Rng) -> [u8; 7] {
    let [_, b0, b1, b2, b3, b4, b5, b6] = rng.next().to_be_bytes();
    [b0, b1, b2, b3, b4, b5, b6]
}

/// A 6-bit AIS code valid in an identification: `A-Z`, `-./0-9`, space.
fn valid_callsign_code(rng: &mut Rng) -> u32 {
    match rng.below(4) {
        0 => rng.between(1, 26),
        1 => rng.between(45, 57),
        2 => 32,
        _ => rng.pick(&[0, 32, 1, 26, 45, 57]),
    }
}

fn bds10(rng: &mut Rng) -> [u8; 7] {
    let mut mb = random_mb(rng);
    mb[0] = 0x10;
    if rng.chance(85) {
        put_mb(&mut mb, 10, 14, 0);
    }
    mb
}

fn bds17(rng: &mut Rng) -> [u8; 7] {
    let mut mb = [0; 7];
    match rng.below(4) {
        0 => put_mb(&mut mb, 1, 5, 0b11111),
        1 => {}
        _ => put_mb(&mut mb, 1, 6, rng.below(64)),
    }
    if rng.chance(50) {
        put_mb(&mut mb, 6, 6, 1);
    }
    put_mb(&mut mb, 7, 7, u32::from(rng.chance(70)));
    match rng.below(3) {
        0 => {
            for bit in [9, 16, 24] {
                put_mb(&mut mb, bit, bit, 1);
            }
        }
        1 => {}
        _ => {
            for bit in [9, 16, 24] {
                put_mb(&mut mb, bit, bit, rng.below(2));
            }
        }
    }
    for bit in [10, 11, 12, 13, 14, 20, 21, 22] {
        put_mb(&mut mb, bit, bit, u32::from(rng.chance(10)));
    }
    put_mb(&mut mb, 8, 8, rng.below(2));
    for bit in [15, 17, 18, 19, 23] {
        put_mb(&mut mb, bit, bit, u32::from(rng.chance(30)));
    }
    if rng.chance(5) {
        let bit = rng.between(25, 56);
        put_mb(&mut mb, bit, bit, 1);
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
        put_mb(&mut mb, first, first + 5, code);
    }
    mb
}

fn bds30(rng: &mut Rng) -> [u8; 7] {
    let mut mb = random_mb(rng);
    mb[0] = 0x30;
    mb
}

fn bds40(rng: &mut Rng) -> [u8; 7] {
    let mut mb = [0; 7];
    for (status, first, last) in [(1, 2, 13), (14, 15, 26)] {
        if rng.chance(60) {
            put_mb(&mut mb, status, status, 1);
            let raw = rng.edge_or_random(12, &[0, 1, 62, 63, 64, 1875, 3124, 3125, 3126, 4095]);
            let value = if rng.chance(75) {
                rng.between(63, 3125)
            } else {
                raw
            };
            put_mb(&mut mb, first, last, value);
        } else if rng.chance(10) {
            put_mb(&mut mb, first, last, rng.below(4096));
        }
    }
    if rng.chance(60) {
        put_mb(&mut mb, 27, 27, 1);
        let raw = rng.edge_or_random(12, &[0, 1, 999, 1000, 1001, 2132, 2999, 3000, 3001, 4095]);
        let value = if rng.chance(75) {
            rng.between(1000, 3000)
        } else {
            raw
        };
        put_mb(&mut mb, 28, 39, value);
    } else if rng.chance(10) {
        put_mb(&mut mb, 28, 39, rng.below(4096));
    }
    if rng.chance(5) {
        put_mb(&mut mb, 40, 47, rng.between(1, 255));
    }
    put_mb(&mut mb, 48, 48, u32::from(rng.chance(55)));
    if rng.chance(85) || mb[5] & 1 == 1 {
        put_mb(&mut mb, 49, 51, rng.below(8));
    }
    if rng.chance(5) {
        put_mb(&mut mb, 52, 53, rng.between(1, 3));
    }
    put_mb(&mut mb, 54, 54, u32::from(rng.chance(55)));
    put_mb(&mut mb, 55, 56, rng.below(4));
    mb
}

/// A sign and 9-bit raw value whose scaled magnitude is plausible (`limit` is
/// the largest plausible positive raw).
fn signed_raw(rng: &mut Rng, limit: u32) -> (u32, u32) {
    match rng.below(4) {
        0 => (0, rng.between(0, limit)),
        1 => (1, rng.between(511 - limit, 511)),
        _ => (rng.below(2), rng.below(512)),
    }
}

fn bds44(rng: &mut Rng) -> [u8; 7] {
    let mut mb = [0; 7];
    let source = if rng.chance(90) {
        rng.below(7)
    } else {
        rng.below(16)
    };
    put_mb(&mut mb, 1, 4, source);
    for (status, first, last) in [(5, 6, 23), (35, 36, 46), (47, 48, 49), (50, 51, 56)] {
        let valid = rng.chance(60);
        put_mb(&mut mb, status, status, u32::from(valid));
        if valid || rng.chance(8) {
            let width = last - first + 1;
            put_mb(&mut mb, first, last, rng.below(1 << width));
        }
    }
    put_mb(&mut mb, 24, 24, rng.below(2));
    let temperature = match rng.below(4) {
        0 => rng.between(0, 512),
        1 => rng.between(512, 1023),
        2 => rng.pick(&[0, 511, 512, 513, 1023]),
        _ => rng.below(1024),
    };
    put_mb(&mut mb, 25, 34, temperature);
    mb
}

fn bds50(rng: &mut Rng) -> [u8; 7] {
    let mut mb = [0; 7];
    for status in [1, 12, 24, 46] {
        put_mb(&mut mb, status, status, u32::from(rng.chance(93)));
    }
    let (sign, raw) = match rng.below(4) {
        0 => (0, rng.between(0, 228)),
        1 => (1, rng.between(284, 511)),
        2 => (rng.below(2), rng.pick(&[0, 227, 228, 284, 285, 511])),
        _ => (rng.below(2), rng.below(512)),
    };
    put_mb(&mut mb, 2, 2, sign);
    put_mb(&mut mb, 3, 11, raw);
    put_mb(&mut mb, 13, 13, rng.below(2));
    put_mb(&mut mb, 14, 23, rng.below(1024));
    for (first, last) in [(25, 34), (47, 56)] {
        let value = if rng.chance(75) {
            rng.between(25, 350)
        } else {
            rng.edge_or_random(10, &[0, 24, 25, 26, 349, 350, 351, 1023])
        };
        put_mb(&mut mb, first, last, value);
    }
    if rng.chance(75) {
        put_mb(&mut mb, 35, 35, 1);
    }
    let (sign, raw) = signed_raw(rng, 320);
    if mb[4] & 0x20 != 0 || rng.chance(15) {
        put_mb(&mut mb, 36, 36, sign);
        put_mb(&mut mb, 37, 45, raw);
    }
    mb
}

fn bds60(rng: &mut Rng) -> [u8; 7] {
    let mut mb = [0; 7];
    for status in [1, 13, 24] {
        put_mb(&mut mb, status, status, u32::from(rng.chance(93)));
    }
    put_mb(&mut mb, 2, 2, rng.below(2));
    put_mb(&mut mb, 3, 12, rng.below(1024));
    let ias = if rng.chance(75) {
        rng.between(50, 700)
    } else {
        rng.edge_or_random(10, &[0, 49, 50, 51, 699, 700, 701, 1023])
    };
    put_mb(&mut mb, 14, 23, ias);
    let mach = if rng.chance(75) {
        rng.between(25, 225)
    } else {
        rng.edge_or_random(10, &[0, 24, 25, 26, 224, 225, 226, 1023])
    };
    put_mb(&mut mb, 25, 34, mach);
    for (status, sign, first, last) in [(35, 36, 37, 45), (46, 47, 48, 56)] {
        let (sign_bit, raw) = signed_raw(rng, 187);
        let valid = rng.chance(60);
        put_mb(&mut mb, status, status, u32::from(valid));
        if valid || rng.chance(10) {
            put_mb(&mut mb, sign, sign, sign_bit);
            put_mb(&mut mb, first, last, raw);
        }
    }
    mb
}

/// A payload that can score as both BDS 5,0 and BDS 6,0, so a top tie is
/// reached.
fn dual_5060(rng: &mut Rng) -> [u8; 7] {
    let mut mb = [0; 7];
    for status in [1, 12, 13, 24, 46] {
        put_mb(&mut mb, status, status, 1);
    }
    put_mb(&mut mb, 35, 35, u32::from(rng.chance(85)));
    put_mb(&mut mb, 2, 2, 0);
    put_mb(&mut mb, 3, 12, rng.between(0, 455));
    put_mb(&mut mb, 12, 12, 1);
    put_mb(&mut mb, 14, 23, rng.between(50, 700));
    put_mb(&mut mb, 25, 34, rng.between(25, 225));
    put_mb(&mut mb, 36, 36, 0);
    put_mb(&mut mb, 37, 45, rng.between(0, 187));
    put_mb(&mut mb, 47, 56, rng.between(25, 187));
    mb
}

/// A Comm-B payload: empty, random, shaped like one of the registers the
/// inference scores, or such a payload with a few bits flipped so near-miss
/// rejections are reached.
fn comm_b_payload(rng: &mut Rng) -> [u8; 7] {
    let generators: [fn(&mut Rng) -> [u8; 7]; 9] = [
        bds10, bds17, bds20, bds30, bds40, bds44, bds50, bds60, dual_5060,
    ];
    match rng.below(24) {
        0 => random_mb(rng),
        1 | 2 => [0; 7],
        3..=17 => rng.pick(&generators)(rng),
        18..=21 => {
            let mut mb = rng.pick(&generators)(rng);
            for _ in 0..rng.between(1, 2) {
                let bit = rng.between(1, 56);
                let current = u32::from(
                    mb[usize::try_from((bit - 1) / 8).expect("small")] >> (7 - (bit - 1) % 8) & 1,
                );
                put_mb(&mut mb, bit, bit, current ^ 1);
            }
            mb
        }
        _ => {
            // Uniform bytes almost never carry a BDS identifier.
            let mut mb = random_mb(rng);
            mb[0] = rng.pick(&[0x10, 0x20, 0x30]);
            mb
        }
    }
}

/// The 13-bit altitude field of a DF20: a barometric altitude in 25 ft steps
/// (Q bit set) most of the time, so the altitude the Comm-B checks read is
/// valid; otherwise zero, metric, or arbitrary.
fn altitude_field(rng: &mut Rng) -> u16 {
    let field = match rng.below(10) {
        0 => 0,
        1..=7 => {
            let n = if rng.chance(30) {
                rng.pick(&[0, 1, 39, 40, 41, 99, 100, 101, 1443, 1444, 1445, 2046, 2047])
            } else {
                rng.below(2048)
            };
            // 11-bit N: bits 10..5 at 12..7, bit 4 at 5, bits 3..0 at 3..0,
            // with the Q bit (bit 4) set and the M bit (bit 6) clear.
            (n >> 5) << 7 | ((n >> 4) & 1) << 5 | 0x10 | (n & 0xf)
        }
        8 => rng.below(0x2000) | 0x40,
        _ => rng.below(0x2000),
    };
    u16::try_from(field).expect("13 bits")
}

/// Puts `field` into the 13-bit altitude (or identity) field of a DF20 or
/// DF21 frame body.
fn set_field13(body: &mut [u8], field: u16) {
    body[2] = (body[2] & 0xe0) | u8::try_from(field >> 8 & 0x1f).expect("5 bits");
    body[3] = u8::try_from(field & 0xff).expect("a byte");
}

/// How many addresses the generator remembers as senders.
const POOL_SIZE: usize = 12;

/// Whether a sequence carries network metadata and configuration changes
/// between its frames.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Input {
    Local,
    Network,
}

/// Whether `!remote` changes in the middle of a matrix sequence.
#[derive(Clone, Copy)]
enum RemoteChanges {
    Fixed,
    Flipping,
}

/// Builds a sequence's input line by line.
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

    /// A Comm-B payload.
    fn mb(&mut self) -> [u8; 7] {
        comm_b_payload(&mut self.rng)
    }

    /// Flips one of the five downlink format bits `percent` of the time,
    /// which `fixdf` may repair.
    fn df_error(&mut self, frame: &mut [u8], percent: u32) {
        if self.rng.chance(percent) {
            let bit = usize::try_from(self.rng.below(5)).expect("small");
            flip(frame, bit);
        }
    }

    fn short_address_parity(&mut self) {
        let df = [0_u8, 4, 5][usize::try_from(self.rng.below(3)).expect("small")];
        let first = first_byte(df, self.rng.byte());
        let body = self.random_body(first, 4);
        let sender = self.sender();
        let mut frame = with_syndrome(&body, MessageBits::Short, sender);
        if self.rng.chance(20) {
            let count = 1 + self.rng.below(2);
            self.damage(&mut frame, count);
        }
        self.df_error(&mut frame, 8);
        self.frame(&frame);
    }

    fn long_address_parity(&mut self) {
        let df = [16_u8, 20, 21, 24, 25, 26, 27, 28, 29, 30, 31]
            [usize::try_from(self.rng.below(11)).expect("small")];
        let first = first_byte(df, self.rng.byte());
        let mut body = self.random_body(first, 11);
        if matches!(df, 20 | 21) {
            if self.rng.chance(75) {
                // Comm-B is only decoded when DR is zero.
                body[1] &= 0x07;
            }
            if df == 20 && self.rng.chance(70) {
                let field = altitude_field(&mut self.rng);
                set_field13(&mut body, field);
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
        self.df_error(&mut frame, 6);
        self.frame(&frame);
    }

    /// A DF20 or DF21 around a register-shaped payload: DR is zero nearly
    /// always, so the Comm-B inference runs, and a DF20's altitude field is
    /// mostly a valid barometric altitude.
    fn comm_b_frame(&mut self) {
        let df = if self.rng.chance(60) { 20_u8 } else { 21 };
        let first = first_byte(df, self.rng.byte());
        let mut body = self.random_body(first, 11);
        if self.rng.chance(92) {
            body[1] &= 0x07;
        }
        if df == 20 && self.rng.chance(85) {
            let field = altitude_field(&mut self.rng);
            set_field13(&mut body, field);
        }
        body[4..11].copy_from_slice(&self.mb());
        let sender = self.sender();
        let mut frame = with_syndrome(&body, MessageBits::Long, sender);
        if self.rng.chance(8) {
            let count = 1 + self.rng.below(2);
            self.damage(&mut frame, count);
        }
        self.df_error(&mut frame, 4);
        self.frame(&frame);
    }

    fn all_call(&mut self) {
        let addr = self.sender();
        let capability = self.rng.byte() & 7;
        let [a, b, c] = address_bytes(addr);
        let body = [first_byte(11, capability), a, b, c];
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
        self.df_error(&mut frame, 8);
        self.frame(&frame);
        if self.rng.chance(50) && !self.pool.contains(&addr) && self.pool.len() < POOL_SIZE {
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
            first_byte(df, self.rng.byte()),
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
            first_byte(17, self.rng.pick(&[4, 5, 4, 5, 0, 1, 2, 3, 6, 7]))
        } else {
            // DF18 with every control field.
            first_byte(18, u8::try_from(self.rng.below(8)).expect("3 bits"))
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
        let first = first_byte(df, self.rng.byte());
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
                frame[usize::try_from(7 + self.rng.below(7)).expect("small")] = self.rng.byte() | 1;
                self.frame(&frame);
            }
            _ => {
                // A long frame cut to 7 bytes, as a Beast short frame.
                let df = if self.rng.chance(50) { 17_u8 } else { 20 };
                let mut body = self.random_body(first_byte(df, 0), 11);
                body[4] = 0x20;
                let frame = with_syndrome(&body, MessageBits::Long, 0);
                self.frame(&frame[..7]);
            }
        }
    }

    /// A change of `!remote` and `!timestamp`, for the sequences with
    /// network input.
    fn metadata(&mut self) {
        let remote = u8::from(self.rng.chance(70));
        self.directive(&format!("!remote {remote}"));
        self.timestamp_change();
    }

    /// A change of `!timestamp`: zero, the MLAT magic value in both
    /// spellings, or a random clock.
    fn timestamp_change(&mut self) {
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
    /// the network sequences, metadata and configuration changes.
    fn run(&mut self, steps: usize, input: Input) {
        let network = input == Input::Network;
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
    fn run_es(&mut self, steps: usize, input: Input) {
        let network = input == Input::Network;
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
        if self.pool.len() < POOL_SIZE && !self.pool.contains(&addr) {
            self.pool.push(addr);
        }
    }

    /// A 2-byte Mode A/C line.
    fn mode_a(&mut self) {
        let value = self.rng.below(0x1_0000);
        writeln!(self.lines, "{value:04x}").expect("writing to a String");
    }

    fn finish(self, name: impl Into<String>) -> Sequence {
        Sequence {
            name: name.into(),
            input: self.lines,
        }
    }

    /// Establishes `count` addresses the way a receiver learns them: a DF11
    /// all-call reply with interrogator identifier 0, then a clean DF17
    /// identification, from the same sender.
    fn establish(&mut self, count: usize) {
        for _ in 0..count {
            let addr = self.rng.address();
            let [a, b, c] = address_bytes(addr);
            let capability = self.rng.byte() & 7;
            let frame = with_syndrome(
                &[first_byte(11, capability), a, b, c],
                MessageBits::Short,
                0,
            );
            self.frame(&frame);
            let me = self.me_ident();
            let first = first_byte(17, self.rng.pick(&[4, 5]));
            let frame = es_frame(first, addr, me);
            self.frame(&frame);
            if !self.pool.contains(&addr) && self.pool.len() < POOL_SIZE {
                self.pool.push(addr);
            }
        }
    }

    /// The mix of every frame kind, for the configuration matrix. Timestamps
    /// change throughout; `!remote` changes too only when `remote` allows.
    fn mix(&mut self, steps: usize, remote: RemoteChanges) {
        for _ in 0..steps {
            match self.rng.below(100) {
                0..=1 => self.filter_add(),
                2..=3 => self.directive("!expire"),
                4..=6 => match remote {
                    RemoteChanges::Fixed => self.timestamp_change(),
                    RemoteChanges::Flipping => self.metadata(),
                },
                7..=11 => self.mode_a(),
                12..=26 => self.all_call(),
                27..=37 => self.short_address_parity(),
                38..=47 => self.long_address_parity(),
                48..=55 => self.comm_b_frame(),
                56..=60 => self.extended_squitter(),
                61..=82 => self.es_structured(),
                83..=88 => self.other_format(),
                _ => self.degenerate(),
            }
        }
    }
}

/// Sets the bits `first..=last` (C's numbering: bit 1 is the top bit of the
/// 56-bit ME) of `me` to `value`.
pub(crate) fn put(me: &mut u64, first: u32, last: u32, value: u64) {
    let mask = (1_u64 << (last - first + 1)) - 1;
    let shift = 56 - last;
    *me = (*me & !(mask << shift)) | ((value & mask) << shift);
}

/// The first byte of a frame: the 5-bit downlink format over the 3 bits
/// that follow it (capability, control field, or whatever the format puts
/// there).
pub(crate) const fn first_byte(df: u8, low3: u8) -> u8 {
    (df << 3) | (low3 & 7)
}

/// A DF17/18 frame with a good CRC: `first` is the whole first byte
/// (format and capability or control field).
pub(crate) fn es_frame(first: u8, addr: u32, me: u64) -> Vec<u8> {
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

fn audit(name: &str, header: &[&str]) -> Sequence {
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

fn generated(name: &str, seed: u64, header: &[&str], steps: usize, input: Input) -> Sequence {
    let mut builder = Builder::new(seed, header);
    builder.run(steps, input);
    builder.finish(name)
}

fn generated_es(name: &str, seed: u64, header: &[&str], steps: usize, input: Input) -> Sequence {
    let mut builder = Builder::new(seed, header);
    builder.run_es(steps, input);
    builder.finish(name)
}

/// How many addresses a matrix sequence establishes before its mix.
const MATRIX_ESTABLISHED: usize = 12;

/// How many steps of the mix each matrix sequence runs.
const MATRIX_STEPS: usize = 22_000;

/// How many steps of the mix each dedicated verbatim / ingest / garbage
/// sequence runs.
const DEDICATED_STEPS: usize = 14_000;

/// When a matrix sequence's settings take effect.
#[derive(Clone, Copy)]
enum Timing {
    /// Every directive before the first frame.
    Head,
    /// `!nfix` before the first frame (it must be); the rest start at the
    /// opposite value and change a third of the way in.
    MidStream,
}

/// One cell of the `nfix` x `decode_all` x `fixdf` x `remote` matrix.
#[derive(Clone, Copy)]
struct Cell {
    nfix: u32,
    decode_all: u32,
    fixdf: u32,
    remote: u32,
}

impl Cell {
    /// The cell's index in 0..24, which seeds its sequences.
    fn index(self) -> u64 {
        u64::from(self.nfix) * 8
            + u64::from(self.decode_all) * 4
            + u64::from(self.fixdf) * 2
            + u64::from(self.remote)
    }
}

fn matrix_sequence(cell: Cell, timing: Timing) -> Sequence {
    let seed = 0x4d41_5452_0000 + cell.index() * 2 + u64::from(matches!(timing, Timing::MidStream));
    let mut builder = Builder::new(seed, &[]);
    builder.directive(&format!("!nfix {}", cell.nfix));
    let settings = [
        ("decode_all", cell.decode_all),
        ("fixdf", cell.fixdf),
        ("remote", cell.remote),
    ];
    for (name, value) in settings {
        let initial = match timing {
            Timing::Head => value,
            Timing::MidStream => 1 - value,
        };
        builder.directive(&format!("!{name} {initial}"));
    }
    let remote = RemoteChanges::Fixed;
    builder.establish(MATRIX_ESTABLISHED);
    match timing {
        Timing::Head => builder.mix(MATRIX_STEPS, remote),
        Timing::MidStream => {
            builder.mix(MATRIX_STEPS / 3, remote);
            for (name, value) in settings {
                builder.directive(&format!("!{name} {value}"));
            }
            builder.mix(MATRIX_STEPS - MATRIX_STEPS / 3, remote);
        }
    }
    let when = match timing {
        Timing::Head => "set at the head",
        Timing::MidStream => "set mid-stream",
    };
    builder.finish(format!(
        "matrix nfix {} decode_all {} fixdf {} remote {} ({when})",
        cell.nfix, cell.decode_all, cell.fixdf, cell.remote
    ))
}

/// Every `nfix` x `decode_all` x `fixdf` x `remote` combination, each with
/// its settings at the head and again changed mid-stream.
fn matrix_specs() -> Vec<Spec> {
    let mut specs: Vec<Spec> = Vec::new();
    for nfix in 0..3 {
        for decode_all in 0..2 {
            for fixdf in 0..2 {
                for remote in 0..2 {
                    let cell = Cell {
                        nfix,
                        decode_all,
                        fixdf,
                        remote,
                    };
                    for timing in [Timing::Head, Timing::MidStream] {
                        specs.push(Box::new(move || matrix_sequence(cell, timing)));
                    }
                }
            }
        }
    }
    specs
}

/// `verbatim` x `ingest` x `garbage`, with `!remote` and `!timestamp`
/// changing throughout.
fn network_specs() -> Vec<Spec> {
    let mut specs: Vec<Spec> = Vec::new();
    for verbatim in 0..2_u64 {
        for ingest in 0..2_u64 {
            for garbage in 0..2_u64 {
                specs.push(Box::new(move || {
                    let seed = 0x4e45_5400_0000 + verbatim * 4 + ingest * 2 + garbage;
                    let mut builder = Builder::new(seed, &[]);
                    for (name, value) in [
                        ("verbatim", verbatim),
                        ("ingest", ingest),
                        ("garbage", garbage),
                    ] {
                        builder.directive(&format!("!{name} {value}"));
                    }
                    builder.establish(MATRIX_ESTABLISHED);
                    builder.mix(DEDICATED_STEPS, RemoteChanges::Flipping);
                    builder.finish(format!(
                        "network verbatim {verbatim} ingest {ingest} garbage {garbage}"
                    ))
                }));
            }
        }
    }
    specs
}

fn spec(build: impl Fn() -> Sequence + Send + Sync + 'static) -> Spec {
    Box::new(build)
}

/// The older mixes of every downlink format, in each configuration.
fn frame_mix_specs() -> Vec<Spec> {
    vec![
        spec(|| audit("audit", &[])),
        spec(|| audit("audit, decode_all", &["!decode_all 1"])),
        spec(|| generated("nfix 1", 0x5eed_0001, &[], 700, Input::Local)),
        spec(|| generated("nfix 0", 0x5eed_0002, &["!nfix 0"], 500, Input::Local)),
        spec(|| generated("nfix 2", 0x5eed_0003, &["!nfix 2"], 600, Input::Local)),
        spec(|| generated("fixdf off", 0x5eed_0004, &["!fixdf 0"], 500, Input::Local)),
        spec(|| {
            generated(
                "decode_all",
                0x5eed_0005,
                &["!decode_all 1"],
                700,
                Input::Local,
            )
        }),
        spec(|| {
            generated(
                "decode_all, nfix 2",
                0x5eed_0006,
                &["!nfix 2", "!decode_all 1"],
                500,
                Input::Local,
            )
        }),
        spec(|| {
            generated(
                "decode_all, nfix 0, fixdf off",
                0x5eed_0007,
                &["!nfix 0", "!decode_all 1", "!fixdf 0"],
                300,
                Input::Local,
            )
        }),
        spec(|| {
            generated(
                "verbatim, remote",
                0x5eed_0008,
                &["!verbatim 1"],
                500,
                Input::Network,
            )
        }),
        spec(|| {
            generated(
                "ingest, remote",
                0x5eed_0009,
                &["!ingest 1"],
                600,
                Input::Network,
            )
        }),
        spec(|| {
            generated(
                "garbage ports, remote",
                0x5eed_000a,
                &["!garbage 1"],
                600,
                Input::Network,
            )
        }),
        spec(|| {
            generated(
                "ingest, garbage, decode_all, remote",
                0x5eed_000b,
                &["!ingest 1", "!garbage 1", "!decode_all 1", "!verbatim 1"],
                700,
                Input::Network,
            )
        }),
    ]
}

/// The older mixes of the extended squitter families, with configuration
/// changes between frames.
fn es_mix_specs() -> Vec<Spec> {
    vec![
        spec(|| generated_es("es", 0x5eed_0101, &[], 3000, Input::Local)),
        spec(|| {
            generated_es(
                "es, decode_all",
                0x5eed_0102,
                &["!decode_all 1"],
                2500,
                Input::Local,
            )
        }),
        spec(|| generated_es("es, nfix 2", 0x5eed_0103, &["!nfix 2"], 2500, Input::Local)),
        spec(|| {
            generated_es(
                "es, nfix 0",
                0x5eed_0104,
                &["!nfix 0", "!decode_all 1"],
                1500,
                Input::Local,
            )
        }),
        spec(|| {
            generated_es(
                "es, fixdf off, config changes",
                0x5eed_0105,
                &["!fixdf 0"],
                3000,
                Input::Local,
            )
        }),
        spec(|| {
            generated_es(
                "es, remote",
                0x5eed_0106,
                &["!verbatim 1"],
                3000,
                Input::Network,
            )
        }),
        spec(|| {
            generated_es(
                "es, ingest, garbage, decode_all, remote",
                0x5eed_0107,
                &["!ingest 1", "!garbage 1", "!decode_all 1"],
                3000,
                Input::Network,
            )
        }),
    ]
}

/// Every generated sequence, in a fixed order, each built when asked for so
/// that they are not all held at once.
pub(crate) fn specs() -> Vec<Spec> {
    let mut specs = matrix_specs();
    specs.extend(network_specs());
    specs.extend(frame_mix_specs());
    specs.extend(es_mix_specs());
    specs
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sequences_are_deterministic() {
        let first = matrix_sequence(
            Cell {
                nfix: 1,
                decode_all: 1,
                fixdf: 0,
                remote: 1,
            },
            Timing::MidStream,
        );
        let second = matrix_sequence(
            Cell {
                nfix: 1,
                decode_all: 1,
                fixdf: 0,
                remote: 1,
            },
            Timing::MidStream,
        );
        assert_eq!(first.input, second.input);
        assert!(first.name.contains("mid-stream"));
    }

    #[test]
    fn matrix_covers_all_cells_twice() {
        assert_eq!(matrix_specs().len(), 48);
        let mut names: Vec<String> = matrix_specs().iter().map(|build| build().name).collect();
        names.sort();
        names.dedup();
        assert_eq!(names.len(), 48, "every matrix sequence has its own name");
    }

    #[test]
    fn altitude_fields_have_the_q_bit_set_when_barometric() {
        let mut rng = Rng(7);
        let mut barometric = 0;
        for _ in 0..1000 {
            let field = altitude_field(&mut rng);
            assert!(field < 0x2000);
            if field & 0x50 == 0x10 {
                barometric += 1;
            }
        }
        assert!(barometric > 500, "only {barometric} barometric altitudes");
    }

    #[test]
    fn comm_b_payloads_reach_every_register() {
        let mut rng = Rng(11);
        let mut first_bytes = std::collections::HashSet::new();
        for _ in 0..2000 {
            first_bytes.insert(comm_b_payload(&mut rng)[0]);
        }
        for bds in [0x10, 0x20, 0x30] {
            assert!(first_bytes.contains(&bds), "no BDS {bds:#x} payload");
        }
    }

    #[test]
    fn establishing_emits_a_clean_all_call_and_a_clean_squitter_per_address() {
        let mut builder = Builder::new(1, &[]);
        builder.establish(3);
        let lines: Vec<&str> = builder.lines.lines().collect();
        assert_eq!(lines.len(), 6);
        for pair in lines.chunks(2) {
            assert_eq!(pair[0].len(), 14, "DF11 is a 7-byte frame");
            assert_eq!(pair[1].len(), 28, "DF17 is a 14-byte frame");
            assert_eq!(first_byte_df(pair[0]), 11);
            assert_eq!(first_byte_df(pair[1]), 17);
        }
    }

    /// The downlink format of a hex frame line.
    fn first_byte_df(line: &str) -> u8 {
        parse_hex(line).expect("hex")[0] >> 3
    }

    #[test]
    fn first_bytes_put_the_format_above_the_low_three_bits() {
        assert_eq!(first_byte(17, 5), 0x8d);
        assert_eq!(first_byte(17, 0), 0x88);
        assert_eq!(first_byte(18, 7), 0x97);
        assert_eq!(first_byte(16, 0), 0x80);
        assert_eq!(first_byte(11, 0), 0x58);
        assert_eq!(first_byte(20, 0xff), 0xa7);
    }

    #[test]
    fn structured_squitters_are_df17_and_df18_and_never_df16() {
        const FRAMES: usize = 4000;
        let mut builder = Builder::new(0x0d17, &[]);
        for _ in 0..FRAMES {
            builder.es_structured();
        }
        let mut counts = std::collections::HashMap::new();
        for line in builder.lines.lines() {
            *counts.entry(first_byte_df(line)).or_insert(0_usize) += 1;
        }
        let count = |df: u8| counts.get(&df).copied().unwrap_or(0);
        // 65% DF17 and 35% DF18, less the 10% x 5% of frames whose format
        // bits a bit-error pattern flips.
        assert!(
            count(17) > FRAMES * 55 / 100,
            "only {} DF17 frames of {FRAMES}",
            count(17)
        );
        assert!(
            count(18) > FRAMES * 30 / 100,
            "only {} DF18 frames of {FRAMES}",
            count(18)
        );
        assert!(
            count(16) < FRAMES / 100,
            "{} DF16 frames: a first byte is built with the wrong format",
            count(16)
        );
    }
}
