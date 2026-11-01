// Copyright (C) 2026 Fred Clausen
// SPDX-License-Identifier: GPL-3.0-or-later

//! Benchmarks for `Decoder::score` and `Decoder::decode` against readsb's
//! `bench_decode`.
//!
//! One iteration is one pass over [`RECORDS`] frames, so ns/op is the reported
//! time divided by [`RECORDS`]. The bench IDs match `harness/README.md`, and the
//! input is also written to `target/bench-inputs/bench_decode.bin` for the C
//! program.
//!
//! The frames are the 03.11 generator's default mix, with its frame builders
//! copied here (a bench cannot import test support) and the mix weighted toward
//! real traffic: about 60% extended squitters (DF17 and DF18) of every type
//! code, then DF11 all-calls, DF0, 4, and 5 replies, Comm-B (DF20 and DF21)
//! replies around register-shaped payloads with mostly valid barometric
//! altitudes, and a few frames of formats decode rejects, all-zero frames, and
//! 7-byte truncations. Roughly one frame in seven carries a one- to three-bit
//! error or a damaged format field. Senders are mostly drawn from a pool of
//! 150 addresses; a record from the pool has `seed` set and its address in
//! `icao`, so both benches see a filter that already knows those aircraft, as a
//! receiver in steady state does.
//!
//! Decode and score run with `OneBit` correction and the default
//! configuration, as the C bench does (`Modes.nfix_crc` 1, `fixDF` 1). As in C,
//! decode starts each frame from a zeroed message, and may add addresses to the
//! filter. The statistics are not reset between frames, as C's are not.

#![expect(clippy::expect_used, reason = "benchmark code")]

#[path = "../../oxide1090-commb/benches/support/mod.rs"]
mod support;

use std::hint::black_box;

use criterion::{Criterion, criterion_group, criterion_main};
use oxide1090_crc::{ErrorCorrection, MessageBits, modes_checksum};
use oxide1090_modes::{DecodeConfig, DecodeStats, Decoder};
use oxide1090_modes_message::ModesMessage;

use support::{Rng, comm_b_payload, write_input};

const RECORDS: usize = 4096;
const RECORD_BYTES: usize = 20;
const SEED: u64 = 0x2545_F491_4F6C_DD1D;
const POOL_SIZE: usize = 150;

impl Rng {
    fn byte(&mut self) -> u8 {
        u8::try_from(self.next() >> 56).expect("a byte")
    }

    fn address(&mut self) -> u32 {
        u32::try_from(self.next() >> 40).expect("24 bits")
    }

    /// 56 random bits: a whole ME field.
    const fn me(&mut self) -> u64 {
        self.next() >> 8
    }
}

struct Record {
    frame: [u8; 14],
    len: u8,
    seed: bool,
    icao: u32,
}

/// A frame of `body` plus three parity bytes giving CRC syndrome `syndrome`.
fn with_syndrome(body: &[u8], bits: MessageBits, syndrome: u32) -> [u8; 14] {
    let mut frame = [0_u8; 14];
    frame
        .get_mut(..body.len())
        .expect("a body inside a frame")
        .copy_from_slice(body);
    let n = bits.bytes();
    let [_, a, b, c] = (modes_checksum(&frame, bits) ^ syndrome).to_be_bytes();
    frame
        .get_mut(n - 3..n)
        .expect("parity inside the frame")
        .copy_from_slice(&[a, b, c]);
    frame
}

const fn address_bytes(addr: u32) -> [u8; 3] {
    let [_, a, b, c] = addr.to_be_bytes();
    [a, b, c]
}

fn flip(frame: &mut [u8; 14], bit: usize) {
    *frame.get_mut(bit / 8).expect("bit inside the frame") ^= 0x80 >> (bit % 8);
}

/// Sets the bits `first..=last` (C's numbering: bit 1 is the top bit of the
/// 56-bit ME) of `me` to `value`.
const fn put(me: &mut u64, first: u32, last: u32, value: u64) {
    let mask = (1_u64 << (last - first + 1)) - 1;
    let shift = 56 - last;
    *me = (*me & !(mask << shift)) | ((value & mask) << shift);
}

/// A DF17/18 frame with a good CRC: `first` is the whole first byte (format and
/// capability or control field).
fn es_frame(first: u8, addr: u32, me: u64) -> [u8; 14] {
    let [a, b, c] = address_bytes(addr);
    let [_, m0, m1, m2, m3, m4, m5, m6] = me.to_be_bytes();
    with_syndrome(
        &[first, a, b, c, m0, m1, m2, m3, m4, m5, m6],
        MessageBits::Long,
        0,
    )
}

/// The 13-bit altitude field of a DF20: a barometric altitude in 25 ft steps
/// (Q bit set) most of the time; otherwise zero, metric, or arbitrary.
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
            ((n >> 5) << 7) | (((n >> 4) & 1) << 5) | 0x10 | (n & 0xf)
        }
        8 => rng.below(0x2000) | 0x40,
        _ => rng.below(0x2000),
    };
    u16::try_from(field).expect("13 bits")
}

/// Puts `field` into the 13-bit altitude (or identity) field of a DF20 or DF21
/// frame body.
fn set_field13(body: &mut [u8; 11], field: u16) {
    let [high, low] = field.to_be_bytes();
    if let Some(byte) = body.get_mut(2) {
        *byte = (*byte & 0xe0) | (high & 0x1f);
    }
    if let Some(byte) = body.get_mut(3) {
        *byte = low;
    }
}

struct Builder {
    rng: Rng,
    pool: Vec<u32>,
    records: Vec<Record>,
}

impl Builder {
    fn new() -> Self {
        let mut rng = Rng(SEED);
        let pool = (0..POOL_SIZE).map(|_| rng.address()).collect();
        Self {
            rng,
            pool,
            records: Vec::with_capacity(RECORDS),
        }
    }

    /// An address from the pool (and whether it is one), or a fresh random one.
    fn sender(&mut self) -> (u32, bool) {
        if self.rng.chance(85) {
            (self.rng.pick(&self.pool), true)
        } else {
            (self.rng.address(), false)
        }
    }

    /// Adds a frame. `known` records seed the filter with the address.
    fn push(&mut self, frame: [u8; 14], len: u8, sender: Option<(u32, bool)>) {
        let (seed, icao) = match sender {
            Some((addr, true)) => (true, addr),
            _ => (false, 0),
        };
        self.records.push(Record {
            frame,
            len,
            seed,
            icao,
        });
    }

    /// Flips `count` distinct random bits of `frame`.
    fn damage(&mut self, frame: &mut [u8; 14], len: usize, count: u32) {
        let mut flipped = Vec::new();
        while u32::try_from(flipped.len()).expect("small") < count {
            let bit = usize::try_from(self.rng.below(u32::try_from(len * 8).expect("small")))
                .expect("small");
            if !flipped.contains(&bit) {
                flip(frame, bit);
                flipped.push(bit);
            }
        }
    }

    /// Flips one of the five downlink format bits `percent` of the time, which
    /// `fixdf` may repair.
    fn df_error(&mut self, frame: &mut [u8; 14], percent: u32) {
        if self.rng.chance(percent) {
            let bit = usize::try_from(self.rng.below(5)).expect("small");
            flip(frame, bit);
        }
    }

    fn random_body<const N: usize>(&mut self, first: u8) -> [u8; N] {
        let mut body = [0_u8; N];
        for byte in &mut body {
            *byte = self.rng.byte();
        }
        if let Some(head) = body.first_mut() {
            *head = first;
        }
        body
    }

    /// The bit-error pattern of an extended squitter, or none.
    fn bit_errors(&mut self, frame: &mut [u8; 14]) {
        match self.rng.below(100) {
            0..=19 => {}
            20..=54 => self.damage(frame, 14, 1),
            55..=74 => self.damage(frame, 14, 2),
            75..=84 => self.damage(frame, 14, 3),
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

    /// DF11, from a sender, with an interrogator identifier and some damage.
    fn all_call(&mut self) {
        let sender = self.sender();
        let capability = self.rng.byte() & 7;
        let [a, b, c] = address_bytes(sender.0);
        let body = [0x58 | capability, a, b, c];
        let iid = match self.rng.below(10) {
            0..=5 => 0,
            6 | 7 => u32::from(self.rng.byte() & 0x7f),
            _ => u32::from(self.rng.byte()) << 7 | u32::from(self.rng.byte() & 0x7f),
        };
        let mut frame = with_syndrome(&body, MessageBits::Short, iid);
        match self.rng.below(10) {
            0 => self.damage(&mut frame, 7, 1),
            1 => self.damage(&mut frame, 7, 2),
            _ => {}
        }
        self.df_error(&mut frame, 4);
        self.push(frame, 7, Some(sender));
    }

    /// DF0, DF4, or DF5: the parity carries the sender's address.
    fn short_address_parity(&mut self) {
        let df = self.rng.pick(&[0_u8, 4, 4, 5]);
        let first = (df << 3) | (self.rng.byte() & 7);
        let body: [u8; 4] = self.random_body(first);
        let sender = self.sender();
        let mut frame = with_syndrome(&body, MessageBits::Short, sender.0);
        if self.rng.chance(8) {
            let count = 1 + self.rng.below(2);
            self.damage(&mut frame, 7, count);
        }
        self.df_error(&mut frame, 3);
        self.push(frame, 7, Some(sender));
    }

    /// DF16 or the Comm-D formats.
    fn long_address_parity(&mut self) {
        let df = self.rng.pick(&[16_u8, 24, 25, 26, 27, 28, 29, 30, 31]);
        let first = (df << 3) | (self.rng.byte() & 7);
        let mut body: [u8; 11] = self.random_body(first);
        if df == 16 && self.rng.chance(50) {
            body[4] = 0x30;
        }
        let sender = self.sender();
        let mut frame = with_syndrome(&body, MessageBits::Long, sender.0);
        if self.rng.chance(8) {
            let count = 1 + self.rng.below(2);
            self.damage(&mut frame, 14, count);
        }
        self.df_error(&mut frame, 3);
        self.push(frame, 14, Some(sender));
    }

    /// A DF20 or DF21 around a register-shaped payload: `DR` is zero nearly
    /// always, so the Comm-B inference runs, and a DF20's altitude field is
    /// mostly a valid barometric altitude.
    fn comm_b_frame(&mut self) {
        let df = if self.rng.chance(60) { 20_u8 } else { 21 };
        let first = (df << 3) | (self.rng.byte() & 7);
        let mut body: [u8; 11] = self.random_body(first);
        if self.rng.chance(92) {
            body[1] &= 0x07;
        }
        if df == 20 && self.rng.chance(85) {
            let field = altitude_field(&mut self.rng);
            set_field13(&mut body, field);
        }
        let payload = comm_b_payload(&mut self.rng);
        body.get_mut(4..11)
            .expect("the payload bytes")
            .copy_from_slice(&payload);
        let sender = self.sender();
        let mut frame = with_syndrome(&body, MessageBits::Long, sender.0);
        if self.rng.chance(8) {
            let count = 1 + self.rng.below(2);
            self.damage(&mut frame, 14, count);
        }
        self.df_error(&mut frame, 4);
        self.push(frame, 14, Some(sender));
    }

    /// A DF17 or DF18 with a random type code and random ME bits, and an
    /// optional bit-error pattern.
    fn extended_squitter(&mut self) {
        let df = if self.rng.chance(92) { 17_u8 } else { 18 };
        let sender = self.sender();
        let [a, b, c] = address_bytes(sender.0);
        let tc = u8::try_from(self.rng.below(32)).expect("5 bits");
        let mut body = vec![
            (df << 3) | (self.rng.byte() & 7),
            a,
            b,
            c,
            (tc << 3) | (self.rng.byte() & 7),
        ];
        body.extend((0..6).map(|_| self.rng.byte()));
        let mut frame = with_syndrome(&body, MessageBits::Long, 0);
        self.bit_errors(&mut frame);
        self.push(frame, 14, Some(sender));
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

    /// Surface position (type codes 5 to 8): the movement scale's boundaries as
    /// often as random codes.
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

    /// Airborne position: every type code of the family, the zero pattern the
    /// CPR filter drops, and Q-bit, Gillham, and zero altitude codes.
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
            // The zero pattern: altitude 0, longitude 0, latitude with twelve
            // zero low bits, type 15.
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
        let second = self.component();
        put(&mut me, 26, 35, second);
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

    /// Operational status: subtypes 0 and 1, versions 0 to 2, and the reserved
    /// bits that gate the capability fields mostly zero.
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
        let first = if self.rng.chance(90) {
            // DF17 with a capability: 4 and 5 are the ground and airborne
            // values the altitude decode depends on.
            0x88 | self.rng.pick(&[4, 5, 4, 5, 0, 1, 2, 3, 6, 7])
        } else {
            // DF18 with every control field.
            0x90 | u8::try_from(self.rng.below(8)).expect("3 bits")
        };
        let sender = self.sender();
        let mut frame = es_frame(first, sender.0, me);
        if self.rng.chance(10) {
            self.bit_errors(&mut frame);
        }
        self.push(frame, 14, Some(sender));
    }

    /// A frame of a downlink format decode has no use for.
    fn other_format(&mut self) {
        let df = self
            .rng
            .pick(&[1_u8, 2, 3, 6, 7, 8, 9, 10, 12, 13, 14, 15, 19, 22, 23]);
        let long = df >= 16;
        let first = (df << 3) | (self.rng.byte() & 7);
        let frame = if long {
            let body: [u8; 14] = self.random_body(first);
            body
        } else {
            let body: [u8; 7] = self.random_body(first);
            let mut frame = [0_u8; 14];
            frame
                .get_mut(..7)
                .expect("a short frame")
                .copy_from_slice(&body);
            frame
        };
        self.push(frame, if long { 14 } else { 7 }, None);
    }

    /// Frames with a zero first half, and long frames cut to 7 bytes.
    fn degenerate(&mut self) {
        match self.rng.below(4) {
            0 => self.push([0; 14], 7, None),
            1 => self.push([0; 14], 14, None),
            2 => {
                let mut frame = [0_u8; 14];
                let at = usize::try_from(7 + self.rng.below(7)).expect("small");
                *frame.get_mut(at).expect("inside the frame") = self.rng.byte() | 1;
                self.push(frame, 14, None);
            }
            _ => {
                // A long frame cut to 7 bytes, as a Beast short frame.
                let df = if self.rng.chance(50) { 17_u8 } else { 20 };
                let mut body: [u8; 11] = self.random_body(df << 3);
                body[4] = 0x20;
                let mut frame = with_syndrome(&body, MessageBits::Long, 0);
                frame.get_mut(7..).expect("the tail").fill(0);
                self.push(frame, 7, None);
            }
        }
    }

    fn step(&mut self) {
        match self.rng.below(100) {
            0..=9 => self.all_call(),
            10..=21 => self.short_address_parity(),
            22..=30 => self.comm_b_frame(),
            31..=32 => self.long_address_parity(),
            33..=45 => self.extended_squitter(),
            46..=94 => self.es_structured(),
            95..=97 => self.other_format(),
            _ => self.degenerate(),
        }
    }
}

fn generate() -> Vec<Record> {
    let mut builder = Builder::new();
    for _ in 0..RECORDS {
        builder.step();
    }
    builder.records
}

/// Writes `bench_decode.bin`: magic `OBDC`, a u32 count, then 20-byte records
/// (frame, `len`, `seed`, `icao`).
fn write_decode_input(records: &[Record]) {
    let mut bytes = Vec::with_capacity(records.len() * RECORD_BYTES);
    for record in records {
        bytes.extend_from_slice(&record.frame);
        bytes.push(record.len);
        bytes.push(u8::from(record.seed));
        bytes.extend_from_slice(&record.icao.to_le_bytes());
    }
    write_input("bench_decode.bin", *b"OBDC", records.len(), &bytes);
}

fn bench_decode(c: &mut Criterion) {
    let records = generate();
    write_decode_input(&records);

    let mut decoder = Decoder::new(ErrorCorrection::OneBit, DecodeConfig::default());
    for record in &records {
        if record.seed {
            decoder.icao_filter_mut().add(record.icao);
        }
    }

    c.bench_function("score_modes_message", |b| {
        b.iter(|| {
            let mut acc = 0_u64;
            for record in &records {
                let score = decoder.score(&record.frame, u32::from(record.len) * 8);
                acc = acc.wrapping_add(u64::from(score.unsigned_abs()));
            }
            black_box(acc)
        });
    });

    let mut stats = DecodeStats::default();
    c.bench_function("decode_modes_message", |b| {
        b.iter(|| {
            let mut acc = 0_u64;
            for record in &records {
                let mut mm = ModesMessage {
                    msg: record.frame,
                    msgbits: i32::from(record.len) * 8,
                    ..ModesMessage::default()
                };
                let result = decoder.decode(&mut mm, &mut stats);
                acc = acc
                    .wrapping_add(u64::from(result.as_c().unsigned_abs()))
                    .wrapping_add(u64::from(mm.addr))
                    .wrapping_add(u64::from(mm.msgtype.unsigned_abs()))
                    .wrapping_add(u64::from(mm.crc));
            }
            black_box(acc)
        });
    });
}

criterion_group!(benches, bench_decode);
criterion_main!(benches);
