// Copyright (C) 2026 Fred Clausen
// SPDX-License-Identifier: GPL-3.0-or-later

//! Benchmark for `mode_a_to_mode_c` against readsb's `bench_modeac`.
//!
//! One iteration is one pass over all 4096 Mode A codes (in a fixed shuffled
//! order), so ns/op is the reported time divided by 4096. The bench ID matches
//! `harness/README.md`, and the input is also written to
//! `target/bench-inputs/bench_modeac.bin` for the C program.

#![expect(clippy::expect_used, reason = "benchmark code")]

use std::fs;
use std::hint::black_box;
use std::path::PathBuf;

use criterion::{Criterion, criterion_group, criterion_main};
use oxide1090_modeac::{index_to_mode_a, mode_a_to_mode_c};

const SEED: u64 = 0xE703_7ED1_A0B4_28DB;

struct XorShift(u64);

impl XorShift {
    const fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    fn below(&mut self, bound: usize) -> usize {
        usize::try_from(self.next() % u64::try_from(bound).expect("bound fits u64"))
            .expect("below a usize bound")
    }
}

/// Every Mode A code in readsb's hex form, shuffled (Fisher-Yates).
fn generate() -> Vec<u32> {
    let mut rng = XorShift(SEED);
    let mut codes: Vec<u32> = (0..4096).map(index_to_mode_a).collect();
    for end in (1..codes.len()).rev() {
        codes.swap(end, rng.below(end + 1));
    }
    codes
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

/// Writes `bench_modeac.bin`: magic `OBMA`, a u32 count, then 4-byte records
/// (`mode_a`).
fn write_input(codes: &[u32]) {
    let dir = target_dir().join("bench-inputs");
    fs::create_dir_all(&dir).expect("create target/bench-inputs");
    let mut bytes = Vec::with_capacity(8 + codes.len() * 4);
    bytes.extend_from_slice(b"OBMA");
    bytes.extend_from_slice(
        &u32::try_from(codes.len())
            .expect("count fits u32")
            .to_le_bytes(),
    );
    for code in codes {
        bytes.extend_from_slice(&code.to_le_bytes());
    }
    fs::write(dir.join("bench_modeac.bin"), bytes).expect("write bench_modeac.bin");
}

fn bench_modeac(c: &mut Criterion) {
    let codes = generate();
    write_input(&codes);

    c.bench_function("mode_a_to_mode_c", |b| {
        b.iter(|| {
            let mut acc = 0_i64;
            for &code in &codes {
                acc += i64::from(mode_a_to_mode_c(code));
            }
            black_box(acc)
        });
    });
}

criterion_group!(benches, bench_modeac);
criterion_main!(benches);
