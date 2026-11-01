// Copyright (C) 2026 Fred Clausen
// SPDX-License-Identifier: GPL-3.0-or-later

//! Benchmark for `decode_comm_b` against readsb's `bench_commb`.
//!
//! One iteration is one pass over [`RECORDS`] records, so ns/op is the reported
//! time divided by [`RECORDS`]. The bench ID matches `harness/README.md`, and
//! the input is also written to `target/bench-inputs/bench_commb.bin` for the C
//! program.
//!
//! The payloads are the 03.11 generator's Comm-B mix: empty, random, shaped
//! like each register the inference scores (BDS 1,0, 1,7, 2,0, 3,0, 4,0, 4,4,
//! 5,0, 6,0), and those with bits flipped. Nearly every record has `DR` zero and
//! no corrected bits, so the inference runs; most carry a valid DF20 barometric
//! altitude, which BDS 6,0's plausibility check reads. As in C, the message is
//! zeroed and filled inside the timed loop.

#![expect(clippy::expect_used, reason = "benchmark code")]

use std::hint::black_box;

use criterion::{Criterion, criterion_group, criterion_main};
use oxide1090_commb::decode_comm_b;
use oxide1090_modes_message::{AltitudeUnit, ModesMessage};

mod support;

use support::{Rng, comm_b_payload, write_input};

const RECORDS: usize = 4096;
const RECORD_BYTES: usize = 16;
const SEED: u64 = 0x9E37_79B9_7F4A_7C15;

struct Record {
    mb: [u8; 7],
    dr: u8,
    corrected_bits: u8,
    baro_alt_valid: bool,
    baro_alt_unit: AltitudeUnit,
    baro_alt: i32,
}

fn generate() -> Vec<Record> {
    let mut rng = Rng(SEED);
    (0..RECORDS)
        .map(|_| {
            let mb = comm_b_payload(&mut rng);
            let dr = if rng.chance(94) {
                0
            } else {
                u8::try_from(rng.between(1, 31)).expect("5 bits")
            };
            let corrected_bits = if rng.chance(95) {
                0
            } else {
                u8::try_from(rng.between(1, 2)).expect("small")
            };
            // A barometric altitude in 25 ft steps, -1,000 to 50,000 ft.
            let steps = i32::try_from(rng.between(0, 2040)).expect("small");
            Record {
                mb,
                dr,
                corrected_bits,
                baro_alt_valid: rng.chance(85),
                baro_alt_unit: if rng.chance(3) {
                    AltitudeUnit::Meters
                } else {
                    AltitudeUnit::Feet
                },
                baro_alt: (steps - 40) * 25,
            }
        })
        .collect()
}

/// Writes `bench_commb.bin`: magic `OBCB`, a u32 count, then 16-byte records
/// (`mb`, `dr`, `correctedbits`, `baro_alt_valid`, `baro_alt_unit`, 1 pad,
/// `baro_alt` as an i32).
fn write_commb_input(records: &[Record]) {
    let mut bytes = Vec::with_capacity(records.len() * RECORD_BYTES);
    for record in records {
        bytes.extend_from_slice(&record.mb);
        bytes.push(record.dr);
        bytes.push(record.corrected_bits);
        bytes.push(u8::from(record.baro_alt_valid));
        bytes.push(match record.baro_alt_unit {
            AltitudeUnit::Feet => 0,
            AltitudeUnit::Meters => 1,
        });
        bytes.push(0);
        bytes.extend_from_slice(&record.baro_alt.to_le_bytes());
    }
    write_input("bench_commb.bin", *b"OBCB", records.len(), &bytes);
}

fn bench_commb(c: &mut Criterion) {
    let records = generate();
    write_commb_input(&records);

    c.bench_function("decode_comm_b", |b| {
        b.iter(|| {
            let mut acc = 0_i64;
            for record in &records {
                let mut mm = ModesMessage {
                    msgtype: 20,
                    mb: record.mb,
                    dr: u32::from(record.dr),
                    correctedbits: i32::from(record.corrected_bits),
                    baro_alt_valid: record.baro_alt_valid,
                    baro_alt: record.baro_alt,
                    baro_alt_unit: record.baro_alt_unit,
                    ..ModesMessage::default()
                };
                if let Some(payload) = mm.msg.get_mut(4..11) {
                    payload.copy_from_slice(&record.mb);
                }
                let format = decode_comm_b(&mut mm);
                acc += i64::from(format.as_c()) + i64::from(mm.baro_alt);
            }
            black_box(acc)
        });
    });
}

criterion_group!(benches, bench_commb);
criterion_main!(benches);
