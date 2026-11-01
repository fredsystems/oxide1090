// Copyright (C) 2026 Fred Clausen
// SPDX-License-Identifier: GPL-3.0-or-later

//! Benchmarks for `getbit` / `getbits` against readsb's `bench_bits`.
//!
//! One iteration is one pass over [`RECORDS`] frames, so ns/op is the reported
//! time divided by [`RECORDS`]. The bench IDs match `harness/README.md`, and the
//! input is also written to `target/bench-inputs/bench_bits.bin` for the C
//! program.

#![expect(clippy::expect_used, reason = "benchmark code")]

use std::fs;
use std::hint::black_box;
use std::path::PathBuf;

use criterion::{Criterion, criterion_group, criterion_main};
use oxide1090_bits::{getbit, getbit_at, getbits, getbits_at};

const RECORDS: usize = 4096;
const SEED: u64 = 0x9E37_79B9_7F4A_7C15;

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

    /// A random frame of the given format: 14 bytes, with a short format's
    /// last seven zero.
    fn frame(&mut self) -> [u8; 14] {
        let df = self.downlink_format();
        let mut frame = [0_u8; 14];
        let length = if df >= 16 { 14 } else { 7 };
        for byte in frame.iter_mut().take(length) {
            *byte = self.byte();
        }
        if let Some(first) = frame.first_mut() {
            *first = (df << 3) | (*first & 7);
        }
        frame
    }
}

struct Record {
    frame: [u8; 14],
    first: u8,
    last: u8,
}

fn generate() -> Vec<Record> {
    let mut rng = XorShift(SEED);
    (0..RECORDS)
        .map(|_| {
            let frame = rng.frame();
            let first = 1 + rng.below(112);
            let last = first + rng.below(32.min(113 - first));
            Record {
                frame,
                first: u8::try_from(first).expect("at most 112"),
                last: u8::try_from(last).expect("at most 112"),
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

/// Writes `bench_bits.bin`: magic `OBBT`, a u32 count, then 16-byte records
/// (frame, first, last).
fn write_input(records: &[Record]) {
    let dir = target_dir().join("bench-inputs");
    fs::create_dir_all(&dir).expect("create target/bench-inputs");
    let mut bytes = Vec::with_capacity(8 + records.len() * 16);
    bytes.extend_from_slice(b"OBBT");
    bytes.extend_from_slice(
        &u32::try_from(records.len())
            .expect("count fits u32")
            .to_le_bytes(),
    );
    for record in records {
        bytes.extend_from_slice(&record.frame);
        bytes.push(record.first);
        bytes.push(record.last);
    }
    fs::write(dir.join("bench_bits.bin"), bytes).expect("write bench_bits.bin");
}

fn bench_bits(c: &mut Criterion) {
    let records = generate();
    write_input(&records);

    c.bench_function("getbits_9_32", |b| {
        b.iter(|| {
            let mut acc = 0_u64;
            for record in &records {
                acc += u64::from(getbits::<9, 32, 14>(&record.frame));
            }
            black_box(acc)
        });
    });
    c.bench_function("getbits_25_56", |b| {
        b.iter(|| {
            let mut acc = 0_u64;
            for record in &records {
                acc += u64::from(getbits::<25, 56, 14>(&record.frame));
            }
            black_box(acc)
        });
    });
    c.bench_function("getbit_33", |b| {
        b.iter(|| {
            let mut acc = 0_u64;
            for record in &records {
                acc += u64::from(getbit::<33, 14>(&record.frame));
            }
            black_box(acc)
        });
    });
    c.bench_function("getbits_at", |b| {
        b.iter(|| {
            let mut acc = 0_u64;
            for record in &records {
                let field = getbits_at(
                    &record.frame,
                    u32::from(record.first),
                    u32::from(record.last),
                );
                acc += field.map_or(0, u64::from);
            }
            black_box(acc)
        });
    });
    c.bench_function("getbit_at", |b| {
        b.iter(|| {
            let mut acc = 0_u64;
            for record in &records {
                acc += getbit_at(&record.frame, u32::from(record.first)).map_or(0, u64::from);
            }
            black_box(acc)
        });
    });
}

criterion_group!(benches, bench_bits);
criterion_main!(benches);
