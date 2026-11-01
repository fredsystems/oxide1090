// Copyright (C) 2026 Fred Clausen
// SPDX-License-Identifier: GPL-3.0-or-later

//! Benchmarks for the three CPR decodes against readsb's `bench_cpr`, and for
//! two ways of evaluating the number of longitude zones `NL`.
//!
//! One iteration is one pass over [`RECORDS`] records, so ns/op is the reported
//! time divided by [`RECORDS`]. The bench IDs match `harness/README.md`, and the
//! input is also written to `target/bench-inputs/bench_cpr.bin` for the C
//! program.
//!
//! The records are built by *encoding* positions, so decodes mostly succeed as
//! they do on real traffic. Each record has a true position, mostly at
//! mid-latitudes. The even/odd pair is that position and one a few hundredths of
//! a degree away, encoded at the airborne scale; about a tenth of the pairs
//! straddle a latitude zone boundary instead, so the retry path runs. A quarter
//! of the records are surface positions: their single relative message is
//! encoded at the surface scale (`surface` set) and their reference is within a
//! degree of the position, against 0.3 degrees for the rest. In a tenth of the
//! records the reference is up to 6 degrees out. All three functions run on
//! every record: the airborne decode succeeds on about nineteen in twenty, and the
//! surface and relative decodes on nearly all (a surface decode of an
//! airborne-scale pair gives a position the reference then places, which costs
//! what a real surface decode costs).
//!
//! The `nl_*` IDs compare C's `cprNLFunction` ladder (the library's, copied here
//! because the function is private, with its three jumps) against a
//! `partition_point` over the same thresholds, on the records' latitudes and on
//! latitudes uniform over -90 to 90. The library uses the ladder.

#![expect(clippy::expect_used, reason = "benchmark code")]

use std::fs;
use std::hint::black_box;
use std::path::PathBuf;

use criterion::{Criterion, criterion_group, criterion_main};
use oxide1090_conv::{ConvUtil, RoundToZero};
use oxide1090_cpr::{
    CprKind, CprParity, decode_cpr_airborne, decode_cpr_relative, decode_cpr_surface,
};

const RECORDS: usize = 4096;
const RECORD_BYTES: usize = 48;
const SEED: u64 = 0xC2B2_AE3D_27D4_EB4F;
const CPR_SCALE: f64 = 131_072.0;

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

    fn chance(&mut self, percent: u32) -> bool {
        self.below(100) < percent
    }

    /// Uniform in `[low, high)`, in steps of a millionth of a degree.
    fn between(&mut self, low: f64, high: f64) -> f64 {
        let fraction = f64::from(self.below(1_000_000)) / 1_000_000.0;
        (high - low).mul_add(fraction, low)
    }
}

// ----- the number of longitude zones, two ways

/// One segment of C's `cprNLFunction`: each threshold in turn, then the next
/// segment.
macro_rules! ladder {
    ($name:ident, $next:ident, [$(($threshold:literal, $zones:literal)),+ $(,)?]) => {
        fn $name(lat: f64) -> i32 {
            $(
                if lat < $threshold {
                    return $zones;
                }
            )+
            $next(lat)
        }
    };
}

const fn one_zone(_lat: f64) -> i32 {
    1
}

ladder!(
    nl_above_60,
    one_zone,
    [
        (61.049_177_74, 29),
        (62.132_166_59, 28),
        (63.204_274_79, 27),
        (64.266_165_23, 26),
        (65.318_453_10, 25),
        (66.361_710_08, 24),
        (67.396_467_74, 23),
        (68.423_220_22, 22),
        (69.442_426_31, 21),
        (70.454_510_75, 20),
        (71.459_864_73, 19),
        (72.458_845_45, 18),
        (73.451_774_42, 17),
        (74.438_934_16, 16),
        (75.420_562_57, 15),
        (76.396_843_91, 14),
        (77.367_894_61, 13),
        (78.333_740_83, 12),
        (79.294_282_25, 11),
        (80.249_232_13, 10),
        (81.198_013_49, 9),
        (82.139_569_81, 8),
        (83.071_994_45, 7),
        (83.991_735_63, 6),
        (84.891_661_91, 5),
        (85.755_416_21, 4),
        (86.535_369_98, 3),
        (87.0, 2),
    ]
);

ladder!(
    nl_above_44_2,
    nl_above_60,
    [
        (45.546_267_23, 42),
        (46.867_332_52, 41),
        (48.160_391_28, 40),
        (49.427_764_39, 39),
        (50.671_501_66, 38),
        (51.893_424_69, 37),
        (53.095_161_53, 36),
        (54.278_174_72, 35),
        (55.443_784_44, 34),
        (56.593_187_56, 33),
        (57.727_473_54, 32),
        (58.847_637_76, 31),
        (59.954_592_77, 30),
    ]
);

ladder!(
    nl_above_30,
    nl_above_44_2,
    [
        (31.772_097_08, 51),
        (33.539_934_36, 50),
        (35.228_995_98, 49),
        (36.850_251_08, 48),
        (38.412_418_92, 47),
        (39.922_566_84, 46),
        (41.386_518_32, 45),
        (42.809_140_12, 44),
        (44.194_549_51, 43),
    ]
);

ladder!(
    nl_up_to_30,
    nl_above_30,
    [
        (10.470_471_30, 59),
        (14.828_174_37, 58),
        (18.186_263_57, 57),
        (21.029_394_93, 56),
        (23.545_044_87, 55),
        (25.829_247_07, 54),
        (27.938_987_10, 53),
        (29.911_356_86, 52),
    ]
);

/// The library's `nl`: the table is symmetric about the equator, and three
/// jumps skip thresholds already known to be below `lat`.
fn nl_ladder(lat: f64) -> i32 {
    let lat = lat.abs();
    if lat > 60.0 {
        return nl_above_60(lat);
    }
    if lat > 44.2 {
        return nl_above_44_2(lat);
    }
    if lat > 30.0 {
        return nl_above_30(lat);
    }
    nl_up_to_30(lat)
}

/// The same thresholds in one sorted table; the zone count falls by one at each.
const THRESHOLDS: [f64; 58] = [
    10.470_471_30,
    14.828_174_37,
    18.186_263_57,
    21.029_394_93,
    23.545_044_87,
    25.829_247_07,
    27.938_987_10,
    29.911_356_86,
    31.772_097_08,
    33.539_934_36,
    35.228_995_98,
    36.850_251_08,
    38.412_418_92,
    39.922_566_84,
    41.386_518_32,
    42.809_140_12,
    44.194_549_51,
    45.546_267_23,
    46.867_332_52,
    48.160_391_28,
    49.427_764_39,
    50.671_501_66,
    51.893_424_69,
    53.095_161_53,
    54.278_174_72,
    55.443_784_44,
    56.593_187_56,
    57.727_473_54,
    58.847_637_76,
    59.954_592_77,
    61.049_177_74,
    62.132_166_59,
    63.204_274_79,
    64.266_165_23,
    65.318_453_10,
    66.361_710_08,
    67.396_467_74,
    68.423_220_22,
    69.442_426_31,
    70.454_510_75,
    71.459_864_73,
    72.458_845_45,
    73.451_774_42,
    74.438_934_16,
    75.420_562_57,
    76.396_843_91,
    77.367_894_61,
    78.333_740_83,
    79.294_282_25,
    80.249_232_13,
    81.198_013_49,
    82.139_569_81,
    83.071_994_45,
    83.991_735_63,
    84.891_661_91,
    85.755_416_21,
    86.535_369_98,
    87.0,
];

/// `NL` by binary search: the thresholds `lat` has reached, counted down from
/// 59. Unlike the ladder, a NaN gives 59 rather than 1; the benchmark has none.
fn nl_partition_point(lat: f64) -> i32 {
    let lat = lat.abs();
    let reached = THRESHOLDS.partition_point(|&threshold| lat >= threshold);
    59 - i32::try_from(reached).expect("at most 58")
}

/// Checks the two agree on every threshold, one ulp either side, and a sweep.
fn check_nl_variants_agree() {
    let mut lats: Vec<f64> = vec![0.0, 30.0, 44.2, 60.0, 90.0, -90.0];
    for &threshold in &THRESHOLDS {
        let bits = threshold.to_bits();
        lats.extend([
            f64::from_bits(bits - 1),
            threshold,
            f64::from_bits(bits + 1),
            -threshold,
        ]);
    }
    lats.extend((0..=1_800_000).map(|step| f64::from(step) / 10_000.0 - 90.0));
    for lat in lats {
        assert_eq!(nl_ladder(lat), nl_partition_point(lat), "NL({lat})");
    }
}

// ----- the encoder that makes the inputs

fn mask_17(value: f64) -> u32 {
    value
        .floor()
        .approx_as_by::<u32, RoundToZero>()
        .expect("a small positive value")
        & 0x1_FFFF
}

/// Encodes a position as the 17-bit CPR latitude and longitude of an even
/// (`odd` false) or odd message, at the airborne or the surface scale.
#[expect(
    clippy::suboptimal_flops,
    reason = "the encoder is the standard formula; the fused form changes nothing the bench measures"
)]
fn encode(lat: f64, lon: f64, odd: bool, surface: bool) -> (u32, u32) {
    let span = if surface { 90.0 } else { 360.0 };
    let parity = i32::from(odd);
    let dlat = span / f64::from(60 - parity);
    let yz = mask_17(CPR_SCALE * (lat.rem_euclid(dlat) / dlat) + 0.5);
    let rlat = dlat * (f64::from(yz) / CPR_SCALE + (lat / dlat).floor());
    let zones = (nl_ladder(rlat) - parity).max(1);
    let dlon = span / f64::from(zones);
    let xz = mask_17(CPR_SCALE * (lon.rem_euclid(dlon) / dlon) + 0.5);
    (yz, xz)
}

struct Record {
    reflat: f64,
    reflon: f64,
    even: (u32, u32),
    odd: (u32, u32),
    single: (u32, u32),
    latest: CprParity,
    kind: CprKind,
}

/// A latitude: mostly the mid-latitudes traffic is densest at, some tropical
/// and high-latitude, a few southern.
fn latitude(rng: &mut XorShift) -> f64 {
    match rng.below(100) {
        0..=69 => rng.between(25.0, 60.0),
        70..=79 => rng.between(0.0, 25.0),
        80..=89 => rng.between(60.0, 78.0),
        _ => rng.between(-50.0, 0.0),
    }
}

fn generate() -> (Vec<Record>, Vec<f64>) {
    let mut rng = XorShift(SEED);
    let mut lats = Vec::with_capacity(RECORDS);
    let records = (0..RECORDS)
        .map(|_| {
            let surface = rng.chance(25);
            let lat = latitude(&mut rng);
            let lon = rng.between(-180.0, 180.0);
            lats.push(lat);

            // A tenth of the pairs: the second message is far enough away to
            // be in another latitude zone.
            let apart = if rng.chance(10) { 2.5 } else { 0.03 };
            let lat_odd = lat + rng.between(-apart, apart);
            let lon_odd = lon + rng.between(-apart, apart);
            let latest = if rng.chance(50) {
                CprParity::Odd
            } else {
                CprParity::Even
            };

            // The reference is near the position, and in a tenth of the
            // records beyond half a cell, so the relative decode gives up.
            let reach = match (surface, rng.chance(10)) {
                (_, true) => 6.0,
                (true, false) => 1.0,
                (false, false) => 0.3,
            };
            Record {
                reflat: lat + rng.between(-reach, reach),
                reflon: lon + rng.between(-reach, reach),
                even: encode(lat, lon, false, false),
                odd: encode(lat_odd, lon_odd, true, false),
                single: encode(lat, lon, latest == CprParity::Odd, surface),
                latest,
                kind: if surface {
                    CprKind::Surface
                } else {
                    CprKind::Airborne
                },
            }
        })
        .collect();
    (records, lats)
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

fn push_i32(bytes: &mut Vec<u8>, value: u32) {
    bytes.extend_from_slice(&i32::try_from(value).expect("a 17-bit field").to_le_bytes());
}

/// Writes `bench_cpr.bin`: magic `OBCP`, a u32 count, then 48-byte records
/// (`reflat`, `reflon`, even and odd latitude and longitude, the relative
/// message's latitude and longitude, `fflag`, `surface`).
fn write_input(records: &[Record]) {
    let dir = target_dir().join("bench-inputs");
    fs::create_dir_all(&dir).expect("create target/bench-inputs");
    let mut bytes = Vec::with_capacity(8 + records.len() * RECORD_BYTES);
    bytes.extend_from_slice(b"OBCP");
    bytes.extend_from_slice(
        &u32::try_from(records.len())
            .expect("count fits u32")
            .to_le_bytes(),
    );
    for record in records {
        bytes.extend_from_slice(&record.reflat.to_le_bytes());
        bytes.extend_from_slice(&record.reflon.to_le_bytes());
        push_i32(&mut bytes, record.even.0);
        push_i32(&mut bytes, record.even.1);
        push_i32(&mut bytes, record.odd.0);
        push_i32(&mut bytes, record.odd.1);
        push_i32(&mut bytes, record.single.0);
        push_i32(&mut bytes, record.single.1);
        bytes.extend_from_slice(&record.latest.as_c().to_le_bytes());
        bytes.extend_from_slice(&record.kind.as_c().to_le_bytes());
    }
    fs::write(dir.join("bench_cpr.bin"), bytes).expect("write bench_cpr.bin");
}

/// Folds a decode's outcome into the accumulator, as the C bench does.
fn fold(acc: u64, outcome: &Result<(f64, f64), oxide1090_cpr::CprError>) -> u64 {
    match outcome {
        Ok((lat, lon)) => acc.wrapping_add(lat.to_bits()).wrapping_add(lon.to_bits()),
        Err(error) => acc.wrapping_add(u64::from(error.as_c().unsigned_abs())),
    }
}

fn bench_cpr(c: &mut Criterion) {
    let (records, _) = generate();
    write_input(&records);

    c.bench_function("decode_cpr_airborne", |b| {
        b.iter(|| {
            let mut acc = 0_u64;
            for r in &records {
                let outcome = decode_cpr_airborne(r.even.0, r.even.1, r.odd.0, r.odd.1, r.latest);
                acc = fold(acc, &outcome);
            }
            black_box(acc)
        });
    });
    c.bench_function("decode_cpr_surface", |b| {
        b.iter(|| {
            let mut acc = 0_u64;
            for r in &records {
                let outcome = decode_cpr_surface(
                    r.reflat, r.reflon, r.even.0, r.even.1, r.odd.0, r.odd.1, r.latest,
                );
                acc = fold(acc, &outcome);
            }
            black_box(acc)
        });
    });
    c.bench_function("decode_cpr_relative", |b| {
        b.iter(|| {
            let mut acc = 0_u64;
            for r in &records {
                let outcome = decode_cpr_relative(
                    r.reflat, r.reflon, r.single.0, r.single.1, r.latest, r.kind,
                );
                acc = fold(acc, &outcome);
            }
            black_box(acc)
        });
    });
}

fn bench_nl(c: &mut Criterion) {
    check_nl_variants_agree();
    let (_, record_lats) = generate();
    let mut rng = XorShift(SEED ^ 0x55AA);
    let uniform: Vec<f64> = (0..RECORDS).map(|_| rng.between(-90.0, 90.0)).collect();

    for (suffix, lats) in [("", &record_lats), ("_uniform", &uniform)] {
        c.bench_function(&format!("nl_ladder{suffix}"), |b| {
            b.iter(|| {
                let mut acc = 0_i64;
                for &lat in lats {
                    acc += i64::from(nl_ladder(lat));
                }
                black_box(acc)
            });
        });
        c.bench_function(&format!("nl_partition_point{suffix}"), |b| {
            b.iter(|| {
                let mut acc = 0_i64;
                for &lat in lats {
                    acc += i64::from(nl_partition_point(lat));
                }
                black_box(acc)
            });
        });
    }
}

criterion_group!(benches, bench_cpr, bench_nl);
criterion_main!(benches);
