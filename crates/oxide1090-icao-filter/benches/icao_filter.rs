// Copyright (C) 2026 Fred Clausen
// SPDX-License-Identifier: GPL-3.0-or-later

//! Benchmarks for `IcaoFilter::test`, `add`, and `expire` against readsb's
//! `bench_icao`.
//!
//! The test and add IDs time one pass over [`RECORDS`] addresses, so ns/op is
//! the reported time divided by [`RECORDS`]. `icao_expire` is one `expire` call
//! per iteration, on a filter that was just filled (the fill, a clone of a
//! prepared filter, is not timed). The bench IDs match `harness/README.md`, and
//! the input is also written to `target/bench-inputs/bench_icao.bin` for the C
//! program.

#![expect(clippy::expect_used, reason = "benchmark code")]

use std::collections::HashSet;
use std::fs;
use std::hint::black_box;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use criterion::{Criterion, criterion_group, criterion_main};
use oxide1090_icao_filter::{IcaoFilter, Membership};

const RECORDS: usize = 1000;
const SEED: u64 = 0xA076_1D64_78BD_642F;

struct XorShift(u64);

impl XorShift {
    const fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    /// A random non-zero 24-bit address.
    fn address(&mut self) -> u32 {
        1 + u32::try_from(self.next() % 0x00FF_FFFF).expect("below 2^24")
    }
}

struct Record {
    addr: u32,
    miss: u32,
}

/// `RECORDS` distinct addresses, and for each a distinct address that is not
/// in that set.
fn generate() -> Vec<Record> {
    let mut rng = XorShift(SEED);
    let mut seen = HashSet::new();
    let mut fresh = |rng: &mut XorShift| loop {
        let candidate = rng.address();
        if seen.insert(candidate) {
            break candidate;
        }
    };
    let addrs: Vec<u32> = (0..RECORDS).map(|_| fresh(&mut rng)).collect();
    let misses: Vec<u32> = (0..RECORDS).map(|_| fresh(&mut rng)).collect();
    addrs
        .into_iter()
        .zip(misses)
        .map(|(addr, miss)| Record { addr, miss })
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

/// Writes `bench_icao.bin`: magic `OBIC`, a u32 count, then 8-byte records
/// (addr, miss).
fn write_input(records: &[Record]) {
    let dir = target_dir().join("bench-inputs");
    fs::create_dir_all(&dir).expect("create target/bench-inputs");
    let mut bytes = Vec::with_capacity(8 + records.len() * 8);
    bytes.extend_from_slice(b"OBIC");
    bytes.extend_from_slice(
        &u32::try_from(records.len())
            .expect("count fits u32")
            .to_le_bytes(),
    );
    for record in records {
        bytes.extend_from_slice(&record.addr.to_le_bytes());
        bytes.extend_from_slice(&record.miss.to_le_bytes());
    }
    fs::write(dir.join("bench_icao.bin"), bytes).expect("write bench_icao.bin");
}

fn filled(records: &[Record]) -> IcaoFilter {
    let mut filter = IcaoFilter::new();
    for record in records {
        filter.add(record.addr);
    }
    filter
}

/// The cost of one `Instant::now()` call, measured as readsb's `bench.h` does.
fn clock_cost() -> Duration {
    const READS: u32 = 1000;
    let start = Instant::now();
    let mut last = start;
    for _ in 0..READS {
        last = Instant::now();
    }
    (last - start) / READS
}

fn bench_icao(c: &mut Criterion) {
    let records = generate();
    write_input(&records);

    let filter = filled(&records);
    for record in &records {
        assert_eq!(filter.test(record.addr), Membership::Present);
        assert_eq!(filter.test(record.miss), Membership::Absent);
    }

    c.bench_function("icao_test_hit", |b| {
        b.iter(|| {
            let mut acc = 0_u64;
            for record in &records {
                acc += u64::from(filter.test(record.addr) == Membership::Present);
            }
            black_box(acc)
        });
    });
    c.bench_function("icao_test_miss", |b| {
        b.iter(|| {
            let mut acc = 0_u64;
            for record in &records {
                acc += u64::from(filter.test(record.miss) == Membership::Present);
            }
            black_box(acc)
        });
    });
    c.bench_function("icao_add", |b| {
        b.iter(|| black_box(filled(&records)));
    });

    let cost = clock_cost();
    c.bench_function("icao_expire", |b| {
        b.iter_custom(|iters| {
            let mut total = Duration::ZERO;
            for _ in 0..iters {
                let mut subject = filter.clone();
                let begin = Instant::now();
                subject.expire();
                total += begin.elapsed().saturating_sub(cost);
                black_box(subject);
            }
            total
        });
    });
}

criterion_group!(benches, bench_icao);
criterion_main!(benches);
