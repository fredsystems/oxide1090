// Copyright (C) 2026 Fred Clausen
// SPDX-License-Identifier: GPL-3.0-or-later

//! Input generation shared by the Comm-B and frame-decode benches.
//!
//! A bench cannot import test support, so this is a copy of the parts of the
//! 03.11 decode generator (`oxide1090-modes/tests/support/generator.rs`) the
//! benches need: the xorshift64 generator and the Comm-B payloads shaped like
//! each register the inference scores. It lives here, in a directory Cargo does
//! not treat as a bench target, and the decode bench includes it by path.
//!
//! The helpers that write the C programs' input files are here too.

use std::fs;
use std::path::PathBuf;

/// xorshift64: deterministic, seeded, good enough for bench input.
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

    pub(crate) fn chance(&mut self, percent: u32) -> bool {
        self.below(100) < percent
    }

    /// Uniform in `low..=high`.
    pub(crate) fn between(&mut self, low: u32, high: u32) -> u32 {
        low + self.below(high - low + 1)
    }

    /// A random element of a non-empty slice.
    pub(crate) fn pick<T: Copy>(&mut self, items: &[T]) -> T {
        let index =
            usize::try_from(self.below(u32::try_from(items.len()).expect("small"))).expect("small");
        *items.get(index).expect("index below the length")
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

/// Writes `value` into bits `first..=last` (1-based, MSB first) of a Comm-B
/// payload.
pub(crate) fn put_mb(mb: &mut [u8; 7], first: u32, last: u32, value: u32) {
    let width = last - first + 1;
    for offset in 0..width {
        let position = first - 1 + offset;
        let byte = mb
            .get_mut(usize::try_from(position / 8).expect("small"))
            .expect("bit inside the payload");
        let shift = 7 - position % 8;
        let wanted = u8::try_from((value >> (width - 1 - offset)) & 1).expect("one bit");
        *byte = (*byte & !(1 << shift)) | (wanted << shift);
    }
}

/// Whether bit `bit` (1-based) of a payload is set.
fn mb_bit(mb: [u8; 7], bit: u32) -> bool {
    let byte = mb
        .get(usize::try_from((bit - 1) / 8).expect("small"))
        .expect("bit inside the payload");
    (byte >> (7 - (bit - 1) % 8)) & 1 == 1
}

const fn random_mb(rng: &mut Rng) -> [u8; 7] {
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

const fn first_byte(mb: &mut [u8; 7], value: u8) {
    if let Some(first) = mb.first_mut() {
        *first = value;
    }
}

fn bds10(rng: &mut Rng) -> [u8; 7] {
    let mut mb = random_mb(rng);
    first_byte(&mut mb, 0x10);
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
    first_byte(&mut mb, 0x20);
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

const fn bds30(rng: &mut Rng) -> [u8; 7] {
    let mut mb = random_mb(rng);
    first_byte(&mut mb, 0x30);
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
    if rng.chance(85) || mb_bit(mb, 48) {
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
    if mb_bit(mb, 35) || rng.chance(15) {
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
pub(crate) fn comm_b_payload(rng: &mut Rng) -> [u8; 7] {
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
                let current = u32::from(mb_bit(mb, bit));
                put_mb(&mut mb, bit, bit, current ^ 1);
            }
            mb
        }
        _ => {
            // Uniform bytes almost never carry a BDS identifier.
            let mut mb = random_mb(rng);
            first_byte(&mut mb, rng.pick(&[0x10, 0x20, 0x30]));
            mb
        }
    }
}

fn target_dir() -> PathBuf {
    std::env::var_os("CARGO_TARGET_DIR").map_or_else(
        || {
            let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
            root.ancestors().nth(2).unwrap_or(&root).join("target")
        },
        PathBuf::from,
    )
}

/// Writes `target/bench-inputs/<name>`: the 4-byte `magic`, the u32 record
/// count, then `records`, which the caller has already laid out.
pub(crate) fn write_input(name: &str, magic: [u8; 4], count: usize, records: &[u8]) {
    let dir = target_dir().join("bench-inputs");
    fs::create_dir_all(&dir).expect("create target/bench-inputs");
    let mut bytes = Vec::with_capacity(8 + records.len());
    bytes.extend_from_slice(&magic);
    bytes.extend_from_slice(&u32::try_from(count).expect("count fits u32").to_le_bytes());
    bytes.extend_from_slice(records);
    fs::write(dir.join(name), bytes).expect("write the bench input");
}
