// Copyright (C) 2026 Fred Clausen
// SPDX-License-Identifier: GPL-3.0-or-later

//! Benchmarks for `modes_checksum` and `CrcTables::diagnose` against readsb's
//! `bench_crc`.
//!
//! One iteration is one pass over [`RECORDS`] records, so ns/op is the reported
//! time divided by [`RECORDS`]. The bench IDs match `harness/README.md`, and the
//! input is also written to `target/bench-inputs/bench_crc.bin` for the C
//! program.

#![expect(clippy::expect_used, reason = "benchmark code")]

use std::fs;
use std::hint::black_box;
use std::path::PathBuf;

use criterion::{Criterion, criterion_group, criterion_main};
use oxide1090_crc::{CrcTables, ErrorCorrection, MessageBits, modes_checksum};

const RECORDS: usize = 4096;
const SEED: u64 = 0xD1B5_4A32_D192_ED03;

/// Downlink formats and their weights, a rough mix of real traffic.
const DF_MIX: [(u8, u32); 9] = [
    (17, 40),
    (11, 15),
    (4, 8),
    (5, 8),
    (20, 8),
    (21, 8),
    (0, 5),
    (16, 3),
    (18, 5),
];

struct XorShift(u64);

impl XorShift {
    const fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    fn below(&mut self, bound: u32) -> u32 {
        u32::try_from(self.next() % u64::from(bound)).expect("below a u32 bound")
    }

    fn byte(&mut self) -> u8 {
        u8::try_from(self.next() >> 56).expect("top byte")
    }

    fn downlink_format(&mut self) -> u8 {
        let total: u32 = DF_MIX.iter().map(|&(_, weight)| weight).sum();
        let mut pick = self.below(total);
        for &(df, weight) in &DF_MIX {
            if pick < weight {
                return df;
            }
            pick -= weight;
        }
        17
    }

    /// A random frame of a random format: 14 bytes, with a short format's last
    /// seven zero. The parity of DF11, DF17, and DF18 is made valid, so their
    /// checksum is zero; the other formats carry an address in the parity field.
    fn frame(&mut self) -> [u8; 14] {
        let df = self.downlink_format();
        let mut frame = [0_u8; 14];
        let bits = if df >= 16 {
            MessageBits::Long
        } else {
            MessageBits::Short
        };
        for byte in frame.iter_mut().take(bits.bytes()) {
            *byte = self.byte();
        }
        if let Some(first) = frame.first_mut() {
            *first = (df << 3) | (*first & 7);
        }
        if matches!(df, 11 | 17 | 18) {
            let tail = bits.bytes() - 3;
            if let Some(parity) = frame.get_mut(tail..bits.bytes()) {
                parity.fill(0);
            }
            let [_, a, b, c] = modes_checksum(&frame, bits).to_be_bytes();
            if let Some(parity) = frame.get_mut(tail..bits.bytes()) {
                parity.copy_from_slice(&[a, b, c]);
            }
        }
        frame
    }
}

struct Record {
    frame: [u8; 14],
    hit_one: u32,
    hit_two: u32,
    miss: u32,
}

fn generate(one: &CrcTables, two: &CrcTables) -> Vec<Record> {
    let mut rng = XorShift(SEED);
    let one_hits: Vec<u32> = one.long_table().iter().map(|e| e.syndrome).collect();
    let two_hits: Vec<u32> = two
        .long_table()
        .iter()
        .filter(|entry| entry.errors == 2)
        .map(|entry| entry.syndrome)
        .collect();

    (0..RECORDS)
        .map(|_| {
            let frame = rng.frame();
            let pick = |rng: &mut XorShift, hits: &[u32]| {
                let index = usize::try_from(rng.below(u32::try_from(hits.len()).expect("small")))
                    .expect("index fits usize");
                *hits.get(index).expect("index below the length")
            };
            let hit_one = pick(&mut rng, &one_hits);
            let hit_two = pick(&mut rng, &two_hits);
            let miss = loop {
                let candidate = 1 + rng.below(0x00FF_FFFF);
                if one.diagnose(candidate, MessageBits::Long).is_none()
                    && two.diagnose(candidate, MessageBits::Long).is_none()
                {
                    break candidate;
                }
            };
            Record {
                frame,
                hit_one,
                hit_two,
                miss,
            }
        })
        .collect()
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

/// Writes `bench_crc.bin`: magic `OBCR`, a u32 count, then 32-byte records
/// (frame, 2 pad, `hit_one`, `hit_two`, miss, 4 pad).
fn write_input(records: &[Record]) {
    let dir = target_dir().join("bench-inputs");
    fs::create_dir_all(&dir).expect("create target/bench-inputs");
    let mut bytes = Vec::with_capacity(8 + records.len() * 32);
    bytes.extend_from_slice(b"OBCR");
    bytes.extend_from_slice(
        &u32::try_from(records.len())
            .expect("count fits u32")
            .to_le_bytes(),
    );
    for record in records {
        bytes.extend_from_slice(&record.frame);
        bytes.extend_from_slice(&[0; 2]);
        bytes.extend_from_slice(&record.hit_one.to_le_bytes());
        bytes.extend_from_slice(&record.hit_two.to_le_bytes());
        bytes.extend_from_slice(&record.miss.to_le_bytes());
        bytes.extend_from_slice(&[0; 4]);
    }
    fs::write(dir.join("bench_crc.bin"), bytes).expect("write bench_crc.bin");
}

fn bench_crc(c: &mut Criterion) {
    let one = CrcTables::new(ErrorCorrection::OneBit);
    let two = CrcTables::new(ErrorCorrection::TwoBit);
    let records = generate(&one, &two);
    write_input(&records);

    c.bench_function("modes_checksum_56", |b| {
        b.iter(|| {
            let mut acc = 0_u64;
            for record in &records {
                acc += u64::from(modes_checksum(&record.frame, MessageBits::Short));
            }
            black_box(acc)
        });
    });
    c.bench_function("modes_checksum_112", |b| {
        b.iter(|| {
            let mut acc = 0_u64;
            for record in &records {
                acc += u64::from(modes_checksum(&record.frame, MessageBits::Long));
            }
            black_box(acc)
        });
    });
    c.bench_function("diagnose_one_bit_hit", |b| {
        b.iter(|| {
            let mut acc = 0_u64;
            for record in &records {
                acc += u64::from(one.diagnose(record.hit_one, MessageBits::Long).is_some());
            }
            black_box(acc)
        });
    });
    c.bench_function("diagnose_one_bit_miss", |b| {
        b.iter(|| {
            let mut acc = 0_u64;
            for record in &records {
                acc += u64::from(one.diagnose(record.miss, MessageBits::Long).is_some());
            }
            black_box(acc)
        });
    });
    c.bench_function("diagnose_two_bit_hit", |b| {
        b.iter(|| {
            let mut acc = 0_u64;
            for record in &records {
                acc += u64::from(two.diagnose(record.hit_two, MessageBits::Long).is_some());
            }
            black_box(acc)
        });
    });
    c.bench_function("diagnose_two_bit_miss", |b| {
        b.iter(|| {
            let mut acc = 0_u64;
            for record in &records {
                acc += u64::from(two.diagnose(record.miss, MessageBits::Long).is_some());
            }
            black_box(acc)
        });
    });
}

criterion_group!(benches, bench_crc);
criterion_main!(benches);
