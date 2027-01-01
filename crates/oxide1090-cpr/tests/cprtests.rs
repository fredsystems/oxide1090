// Copyright (C) 2026 Fred Clausen
// SPDX-License-Identifier: GPL-3.0-or-later

//! The decoders against fixed vectors: readsb's own `cprtests.c` (all 55
//! vectors and 80 checks, each with C's 1e-6 tolerance and also against the
//! exact value the C reference computes), three airborne pairs from
//! `sdre-rust-adsb-parser` (MIT, Frederick Clausen II; each confirmed equal to
//! C's output), and vectors for both error codes.
//!
//! The "exact" values are what readsb's `decodeCPR*` printed for the same input
//! through the harness's `cpr_sweep`, so a decode that merely lands inside the
//! tolerance still fails.

use oxide1090_cpr::{
    CprError, CprKind, CprParity, decode_cpr_airborne, decode_cpr_relative, decode_cpr_surface,
};

/// `cprtests.c`'s tolerance on each coordinate.
const TOLERANCE: f64 = 1e-6;

/// An expected result: C's return code, the value `cprtests.c` expects (checked
/// to [`TOLERANCE`]), and the exact value C computes (checked bit for bit).
struct Expect {
    result: i32,
    lat: f64,
    lon: f64,
    exact_lat: f64,
    exact_lon: f64,
}

impl Expect {
    const fn new(result: i32, lat: f64, lon: f64, exact_lat: f64, exact_lon: f64) -> Self {
        Self {
            result,
            lat,
            lon,
            exact_lat,
            exact_lon,
        }
    }

    /// Checks a decode against this expectation; returns the number of checks made.
    fn check(&self, what: &str, got: Result<(f64, f64), CprError>) {
        let (rc, lat, lon) = match got {
            Ok((lat, lon)) => (0, lat, lon),
            Err(err) => (err.as_c(), 0.0, 0.0),
        };
        assert_eq!(rc, self.result, "{what}: result");
        assert!(
            (lat - self.lat).abs() <= TOLERANCE,
            "{what}: lat {lat} vs {}",
            self.lat
        );
        assert!(
            (lon - self.lon).abs() <= TOLERANCE,
            "{what}: lon {lon} vs {}",
            self.lon
        );
        assert_eq!(
            lat.to_bits(),
            self.exact_lat.to_bits(),
            "{what}: exact lat {lat}"
        );
        assert_eq!(
            lon.to_bits(),
            self.exact_lon.to_bits(),
            "{what}: exact lon {lon}"
        );
    }
}

/// A row of `cprGlobalAirborneTests`.
struct GlobalAirborne {
    even: (u32, u32),
    odd: (u32, u32),
    latest_even: Expect,
    latest_odd: Expect,
}

/// A row of `cprGlobalSurfaceTests`.
struct GlobalSurface {
    reference: (f64, f64),
    even: (u32, u32),
    odd: (u32, u32),
    latest_even: Expect,
    latest_odd: Expect,
}

/// An airborne pair with the position `sdre-rust-adsb-parser` asserts for it.
struct SdrePair {
    even: (u32, u32),
    odd: (u32, u32),
    latest: CprParity,
    lat: f64,
    lon: f64,
}

/// A row of `cprRelativeTests`.
struct Relative {
    reference: (f64, f64),
    field: (u32, u32),
    odd: u32,
    surface: u32,
    expect: Expect,
}

#[rustfmt::skip]
const AIRBORNE: [GlobalAirborne; 2] = [
    GlobalAirborne { even: (80536, 9432), odd: (61720, 9192),
        latest_even: Expect::new(0, 51.686_646, 0.700_156, 51.686_645_507_812_5, 0.700_155_722_128_378_4),
        latest_odd: Expect::new(0, 51.686_763, 0.701_294, 51.686_763_440_148_304, 0.701_293_945_312_5) },
    GlobalAirborne { even: (80534, 9413), odd: (61714, 9144),
        latest_even: Expect::new(0, 51.686_554, 0.698_745, 51.686_553_955_078_125, 0.698_745_315_139_358_1),
        latest_odd: Expect::new(0, 51.686_484, 0.697_632, 51.686_484_126_721_396, 0.697_631_835_937_5) },
];

#[rustfmt::skip]
const SURFACE: [GlobalSurface; 23] = [
    GlobalSurface { reference: (52.00, -180.00), even: (105_730, 9259), odd: (29693, 8997),
        latest_even: Expect::new(0, 52.209_984, 0.176_601 - 180.0, 52.209_983_825_683_594, -179.823_398_590_087_9),
        latest_odd: Expect::new(0, 52.209_976, 0.176_507 - 180.0, 52.209_975_679_041_975, -179.823_492_867_606_03) },
    GlobalSurface { reference: (52.00, -140.00), even: (105_730, 9259), odd: (29693, 8997),
        latest_even: Expect::new(0, 52.209_984, 0.176_601 - 180.0, 52.209_983_825_683_594, -179.823_398_590_087_9),
        latest_odd: Expect::new(0, 52.209_976, 0.176_507 - 180.0, 52.209_975_679_041_975, -179.823_492_867_606_03) },
    GlobalSurface { reference: (52.00, -130.00), even: (105_730, 9259), odd: (29693, 8997),
        latest_even: Expect::new(0, 52.209_984, 0.176_601 - 90.0, 52.209_983_825_683_594, -89.823_398_590_087_89),
        latest_odd: Expect::new(0, 52.209_976, 0.176_507 - 90.0, 52.209_975_679_041_975, -89.823_492_867_606_02) },
    GlobalSurface { reference: (52.00, -50.00), even: (105_730, 9259), odd: (29693, 8997),
        latest_even: Expect::new(0, 52.209_984, 0.176_601 - 90.0, 52.209_983_825_683_594, -89.823_398_590_087_89),
        latest_odd: Expect::new(0, 52.209_976, 0.176_507 - 90.0, 52.209_975_679_041_975, -89.823_492_867_606_02) },
    GlobalSurface { reference: (52.00, -40.00), even: (105_730, 9259), odd: (29693, 8997),
        latest_even: Expect::new(0, 52.209_984, 0.176_601, 52.209_983_825_683_594, 0.176_601_409_912_109_38),
        latest_odd: Expect::new(0, 52.209_976, 0.176_507, 52.209_975_679_041_975, 0.176_507_132_393_973_23) },
    GlobalSurface { reference: (52.00, -10.00), even: (105_730, 9259), odd: (29693, 8997),
        latest_even: Expect::new(0, 52.209_984, 0.176_601, 52.209_983_825_683_594, 0.176_601_409_912_109_38),
        latest_odd: Expect::new(0, 52.209_976, 0.176_507, 52.209_975_679_041_975, 0.176_507_132_393_973_23) },
    GlobalSurface { reference: (52.00, 0.00), even: (105_730, 9259), odd: (29693, 8997),
        latest_even: Expect::new(0, 52.209_984, 0.176_601, 52.209_983_825_683_594, 0.176_601_409_912_109_38),
        latest_odd: Expect::new(0, 52.209_976, 0.176_507, 52.209_975_679_041_975, 0.176_507_132_393_973_23) },
    GlobalSurface { reference: (52.00, 10.00), even: (105_730, 9259), odd: (29693, 8997),
        latest_even: Expect::new(0, 52.209_984, 0.176_601, 52.209_983_825_683_594, 0.176_601_409_912_109_38),
        latest_odd: Expect::new(0, 52.209_976, 0.176_507, 52.209_975_679_041_975, 0.176_507_132_393_973_23) },
    GlobalSurface { reference: (52.00, 40.00), even: (105_730, 9259), odd: (29693, 8997),
        latest_even: Expect::new(0, 52.209_984, 0.176_601, 52.209_983_825_683_594, 0.176_601_409_912_109_38),
        latest_odd: Expect::new(0, 52.209_976, 0.176_507, 52.209_975_679_041_975, 0.176_507_132_393_973_23) },
    GlobalSurface { reference: (52.00, 50.00), even: (105_730, 9259), odd: (29693, 8997),
        latest_even: Expect::new(0, 52.209_984, 0.176_601 + 90.0, 52.209_983_825_683_594, 90.176_601_409_912_11),
        latest_odd: Expect::new(0, 52.209_976, 0.176_507 + 90.0, 52.209_975_679_041_975, 90.176_507_132_393_98) },
    GlobalSurface { reference: (52.00, 130.00), even: (105_730, 9259), odd: (29693, 8997),
        latest_even: Expect::new(0, 52.209_984, 0.176_601 + 90.0, 52.209_983_825_683_594, 90.176_601_409_912_11),
        latest_odd: Expect::new(0, 52.209_976, 0.176_507 + 90.0, 52.209_975_679_041_975, 90.176_507_132_393_98) },
    GlobalSurface { reference: (52.00, 140.00), even: (105_730, 9259), odd: (29693, 8997),
        latest_even: Expect::new(0, 52.209_984, 0.176_601 - 180.0, 52.209_983_825_683_594, -179.823_398_590_087_9),
        latest_odd: Expect::new(0, 52.209_976, 0.176_507 - 180.0, 52.209_975_679_041_975, -179.823_492_867_606_03) },
    GlobalSurface { reference: (52.00, 180.00), even: (105_730, 9259), odd: (29693, 8997),
        latest_even: Expect::new(0, 52.209_984, 0.176_601 - 180.0, 52.209_983_825_683_594, -179.823_398_590_087_9),
        latest_odd: Expect::new(0, 52.209_976, 0.176_507 - 180.0, 52.209_975_679_041_975, -179.823_492_867_606_03) },
    GlobalSurface { reference: (90.00, 0.00), even: (105_730, 9259), odd: (29693, 8997),
        latest_even: Expect::new(0, 52.209_984, 0.176_601, 52.209_983_825_683_594, 0.176_601_409_912_109_38),
        latest_odd: Expect::new(0, 52.209_976, 0.176_507, 52.209_975_679_041_975, 0.176_507_132_393_973_23) },
    GlobalSurface { reference: (52.00, 0.00), even: (105_730, 9259), odd: (29693, 8997),
        latest_even: Expect::new(0, 52.209_984, 0.176_601, 52.209_983_825_683_594, 0.176_601_409_912_109_38),
        latest_odd: Expect::new(0, 52.209_976, 0.176_507, 52.209_975_679_041_975, 0.176_507_132_393_973_23) },
    GlobalSurface { reference: (8.00, 0.00), even: (105_730, 9259), odd: (29693, 8997),
        latest_even: Expect::new(0, 52.209_984, 0.176_601, 52.209_983_825_683_594, 0.176_601_409_912_109_38),
        latest_odd: Expect::new(0, 52.209_976, 0.176_507, 52.209_975_679_041_975, 0.176_507_132_393_973_23) },
    GlobalSurface { reference: (7.00, 0.00), even: (105_730, 9259), odd: (29693, 8997),
        latest_even: Expect::new(0, 52.209_984 - 90.0, 0.135_269, -37.790_016_174_316_406, 0.135_269_165_039_062_5),
        latest_odd: Expect::new(0, 52.209_976 - 90.0, 0.134_299, -37.790_024_320_958_025, 0.134_298_905_082_370_94) },
    GlobalSurface { reference: (-52.00, 0.00), even: (105_730, 9259), odd: (29693, 8997),
        latest_even: Expect::new(0, 52.209_984 - 90.0, 0.135_269, -37.790_016_174_316_406, 0.135_269_165_039_062_5),
        latest_odd: Expect::new(0, 52.209_976 - 90.0, 0.134_299, -37.790_024_320_958_025, 0.134_298_905_082_370_94) },
    GlobalSurface { reference: (-90.00, 0.00), even: (105_730, 9259), odd: (29693, 8997),
        latest_even: Expect::new(0, 52.209_984 - 90.0, 0.135_269, -37.790_016_174_316_406, 0.135_269_165_039_062_5),
        latest_odd: Expect::new(0, 52.209_976 - 90.0, 0.134_299, -37.790_024_320_958_025, 0.134_298_905_082_370_94) },
    GlobalSurface { reference: (-46.00, -180.00), even: (0, 0), odd: (0, 0),
        latest_even: Expect::new(0, -90.0, -180.000_000, -90.0, -180.0),
        latest_odd: Expect::new(0, -90.0, -180.0, -90.0, -180.0) },
    GlobalSurface { reference: (-44.00, -180.00), even: (0, 0), odd: (0, 0),
        latest_even: Expect::new(0, 0.0, -180.000_000, 0.0, -180.0),
        latest_odd: Expect::new(0, 0.0, -180.0, 0.0, -180.0) },
    GlobalSurface { reference: (44.00, -180.00), even: (0, 0), odd: (0, 0),
        latest_even: Expect::new(0, 0.0, -180.000_000, 0.0, -180.0),
        latest_odd: Expect::new(0, 0.0, -180.0, 0.0, -180.0) },
    GlobalSurface { reference: (46.00, -180.00), even: (0, 0), odd: (0, 0),
        latest_even: Expect::new(0, 90.0, -180.000_000, 90.0, -180.0),
        latest_odd: Expect::new(0, 90.0, -180.0, 90.0, -180.0) },
];

#[rustfmt::skip]
const RELATIVE: [Relative; 30] = [
    Relative { reference: (52.00, 0.00), field: (80536, 9432), odd: 0, surface: 0,
        expect: Expect::new(0, 51.686_646, 0.700_156, 51.686_645_507_812_5, 0.700_155_722_128_378_4) },
    Relative { reference: (52.00, 0.00), field: (61720, 9192), odd: 1, surface: 0,
        expect: Expect::new(0, 51.686_763, 0.701_294, 51.686_763_440_148_304, 0.701_293_945_312_5) },
    Relative { reference: (52.00, 0.00), field: (80534, 9413), odd: 0, surface: 0,
        expect: Expect::new(0, 51.686_554, 0.698_745, 51.686_553_955_078_125, 0.698_745_315_139_358_1) },
    Relative { reference: (52.00, 0.00), field: (61714, 9144), odd: 1, surface: 0,
        expect: Expect::new(0, 51.686_484, 0.697_632, 51.686_484_126_721_396, 0.697_631_835_937_5) },
    Relative { reference: (48.70, 0.00), field: (80536, 9432), odd: 0, surface: 0,
        expect: Expect::new(0, 51.686_646, 0.700_156, 51.686_645_507_812_5, 0.700_155_722_128_378_4) },
    Relative { reference: (48.70, 0.00), field: (61720, 9192), odd: 1, surface: 0,
        expect: Expect::new(0, 51.686_763, 0.701_294, 51.686_763_440_148_304, 0.701_293_945_312_5) },
    Relative { reference: (48.70, 0.00), field: (80534, 9413), odd: 0, surface: 0,
        expect: Expect::new(0, 51.686_554, 0.698_745, 51.686_553_955_078_125, 0.698_745_315_139_358_1) },
    Relative { reference: (48.70, 0.00), field: (61714, 9144), odd: 1, surface: 0,
        expect: Expect::new(0, 51.686_484, 0.697_632, 51.686_484_126_721_396, 0.697_631_835_937_5) },
    Relative { reference: (54.60, 0.00), field: (80536, 9432), odd: 0, surface: 0,
        expect: Expect::new(0, 51.686_646, 0.700_156, 51.686_645_507_812_5, 0.700_155_722_128_378_4) },
    Relative { reference: (54.60, 0.00), field: (61720, 9192), odd: 1, surface: 0,
        expect: Expect::new(0, 51.686_763, 0.701_294, 51.686_763_440_148_304, 0.701_293_945_312_5) },
    Relative { reference: (54.60, 0.00), field: (80534, 9413), odd: 0, surface: 0,
        expect: Expect::new(0, 51.686_554, 0.698_745, 51.686_553_955_078_125, 0.698_745_315_139_358_1) },
    Relative { reference: (54.60, 0.00), field: (61714, 9144), odd: 1, surface: 0,
        expect: Expect::new(0, 51.686_484, 0.697_632, 51.686_484_126_721_396, 0.697_631_835_937_5) },
    Relative { reference: (52.00, 5.40), field: (80536, 9432), odd: 0, surface: 0,
        expect: Expect::new(0, 51.686_646, 0.700_156, 51.686_645_507_812_5, 0.700_155_722_128_378_4) },
    Relative { reference: (52.00, 5.40), field: (61720, 9192), odd: 1, surface: 0,
        expect: Expect::new(0, 51.686_763, 0.701_294, 51.686_763_440_148_304, 0.701_293_945_312_5) },
    Relative { reference: (52.00, 5.40), field: (80534, 9413), odd: 0, surface: 0,
        expect: Expect::new(0, 51.686_554, 0.698_745, 51.686_553_955_078_125, 0.698_745_315_139_358_1) },
    Relative { reference: (52.00, 5.40), field: (61714, 9144), odd: 1, surface: 0,
        expect: Expect::new(0, 51.686_484, 0.697_632, 51.686_484_126_721_396, 0.697_631_835_937_5) },
    Relative { reference: (52.00, -4.10), field: (80536, 9432), odd: 0, surface: 0,
        expect: Expect::new(0, 51.686_646, 0.700_156, 51.686_645_507_812_5, 0.700_155_722_128_378_4) },
    Relative { reference: (52.00, -4.10), field: (61720, 9192), odd: 1, surface: 0,
        expect: Expect::new(0, 51.686_763, 0.701_294, 51.686_763_440_148_304, 0.701_293_945_312_5) },
    Relative { reference: (52.00, -4.10), field: (80534, 9413), odd: 0, surface: 0,
        expect: Expect::new(0, 51.686_554, 0.698_745, 51.686_553_955_078_125, 0.698_745_315_139_358_1) },
    Relative { reference: (52.00, -4.10), field: (61714, 9144), odd: 1, surface: 0,
        expect: Expect::new(0, 51.686_484, 0.697_632, 51.686_484_126_721_396, 0.697_631_835_937_5) },
    Relative { reference: (52.00, 0.00), field: (105_730, 9259), odd: 0, surface: 1,
        expect: Expect::new(0, 52.209_984, 0.176_601, 52.209_983_825_683_594, 0.176_601_409_912_109_38) },
    Relative { reference: (52.00, 0.00), field: (29693, 8997), odd: 1, surface: 1,
        expect: Expect::new(0, 52.209_976, 0.176_507, 52.209_975_679_041_975, 0.176_507_132_393_973_23) },
    Relative { reference: (51.46, 0.00), field: (105_730, 9259), odd: 0, surface: 1,
        expect: Expect::new(0, 52.209_984, 0.176_601, 52.209_983_825_683_594, 0.176_601_409_912_109_38) },
    Relative { reference: (51.46, 0.00), field: (29693, 8997), odd: 1, surface: 1,
        expect: Expect::new(0, 52.209_976, 0.176_507, 52.209_975_679_041_975, 0.176_507_132_393_973_23) },
    Relative { reference: (52.95, 0.00), field: (105_730, 9259), odd: 0, surface: 1,
        expect: Expect::new(0, 52.209_984, 0.176_601, 52.209_983_825_683_594, 0.176_601_409_912_109_38) },
    Relative { reference: (52.95, 0.00), field: (29693, 8997), odd: 1, surface: 1,
        expect: Expect::new(0, 52.209_976, 0.176_507, 52.209_975_679_041_975, 0.176_507_132_393_973_23) },
    Relative { reference: (52.00, 1.40), field: (105_730, 9259), odd: 0, surface: 1,
        expect: Expect::new(0, 52.209_984, 0.176_601, 52.209_983_825_683_594, 0.176_601_409_912_109_38) },
    Relative { reference: (52.00, 1.40), field: (29693, 8997), odd: 1, surface: 1,
        expect: Expect::new(0, 52.209_976, 0.176_507, 52.209_975_679_041_975, 0.176_507_132_393_973_23) },
    Relative { reference: (52.00, -1.05), field: (105_730, 9259), odd: 0, surface: 1,
        expect: Expect::new(0, 52.209_984, 0.176_601, 52.209_983_825_683_594, 0.176_601_409_912_109_38) },
    Relative { reference: (52.00, -1.05), field: (29693, 8997), odd: 1, surface: 1,
        expect: Expect::new(0, 52.209_976, 0.176_507, 52.209_975_679_041_975, 0.176_507_132_393_973_23) },
];

#[test]
fn c_global_airborne_vectors() {
    for (index, row) in AIRBORNE.iter().enumerate() {
        let decode =
            |latest| decode_cpr_airborne(row.even.0, row.even.1, row.odd.0, row.odd.1, latest);
        row.latest_even
            .check(&format!("airborne[{index},EVEN]"), decode(CprParity::Even));
        row.latest_odd
            .check(&format!("airborne[{index},ODD]"), decode(CprParity::Odd));
    }
}

#[test]
fn c_global_surface_vectors() {
    for (index, row) in SURFACE.iter().enumerate() {
        let decode = |latest| {
            decode_cpr_surface(
                row.reference.0,
                row.reference.1,
                row.even.0,
                row.even.1,
                row.odd.0,
                row.odd.1,
                latest,
            )
        };
        row.latest_even
            .check(&format!("surface[{index},EVEN]"), decode(CprParity::Even));
        row.latest_odd
            .check(&format!("surface[{index},ODD]"), decode(CprParity::Odd));
    }
}

#[test]
fn c_relative_vectors() {
    for (index, row) in RELATIVE.iter().enumerate() {
        let parity = match row.odd {
            0 => CprParity::Even,
            _ => CprParity::Odd,
        };
        let kind = match row.surface {
            0 => CprKind::Airborne,
            _ => CprKind::Surface,
        };
        row.expect.check(
            &format!("relative[{index}]"),
            decode_cpr_relative(
                row.reference.0,
                row.reference.1,
                row.field.0,
                row.field.1,
                parity,
                kind,
            ),
        );
    }
}

#[test]
fn the_c_vector_tables_have_the_c_sizes() {
    // 55 vectors, 80 checks (each global row is two checks, each relative row one).
    assert_eq!(AIRBORNE.len() + SURFACE.len() + RELATIVE.len(), 55);
    assert_eq!(2 * AIRBORNE.len() + 2 * SURFACE.len() + RELATIVE.len(), 80);
}

/// Three airborne pairs from `sdre-rust-adsb-parser`'s `cpr_calculators.rs`
/// tests (MIT, Copyright (c) 2024 Frederick Clausen II and authors of
/// `libadsb_deku`), each also decoded by readsb's C through `cpr_sweep`. The
/// expected values are the ones sdre asserts, and equal C's output exactly.
#[test]
fn sdre_airborne_pairs() {
    let pairs = [
        SdrePair {
            even: (93_000, 51_372),
            odd: (74_158, 50_194),
            latest: CprParity::Even,
            lat: 52.257_202_148_437_5,
            lon: 3.919_372_558_593_75,
        },
        // High latitude.
        SdrePair {
            even: (108_011, 110_088),
            odd: (75_050, 36_777),
            latest: CprParity::Odd,
            lat: 88.917_474_261_784_96,
            lon: 101.011_047_363_281_25,
        },
        // The longitude index `m` is negative: 8f7c0017581bb01b3e135e818c6f
        // and 8f7c0017581bb481393da48aef5d.
        SdrePair {
            even: (3_487, 4_958),
            odd: (16_540, 81_316),
            latest: CprParity::Odd,
            lat: -35.840_195_478_019_1,
            lon: 150.283_852_435_172_9,
        },
    ];
    for pair in pairs {
        let (got_lat, got_lon) = decode_cpr_airborne(
            pair.even.0,
            pair.even.1,
            pair.odd.0,
            pair.odd.1,
            pair.latest,
        )
        .expect("a valid pair");
        assert_eq!(
            got_lat.to_bits(),
            pair.lat.to_bits(),
            "{:?}: lat {got_lat}",
            pair.even
        );
        assert_eq!(
            got_lon.to_bits(),
            pair.lon.to_bits(),
            "{:?}: lon {got_lon}",
            pair.even
        );
    }
}

#[test]
fn airborne_retry_when_the_pair_straddles_a_latitude_zone() {
    // C returns -1 (checked against cpr_sweep).
    for latest in [CprParity::Even, CprParity::Odd] {
        assert_eq!(
            decode_cpr_airborne(2379, 118_704, 12_249, 47_426, latest),
            Err(CprError::Retry)
        );
    }
}

#[test]
fn airborne_bad_data_when_a_latitude_is_out_of_range() {
    // C returns -2.
    for latest in [CprParity::Even, CprParity::Odd] {
        assert_eq!(
            decode_cpr_airborne(66_963, 93_987, 7_603, 122_060, latest),
            Err(CprError::BadData)
        );
    }
    // A field wider than 17 bits: u32::MAX is C's int -1, and i32::MIN is
    // -2^31, which puts the odd latitude far out of range.
    assert_eq!(
        decode_cpr_airborne(0, 0, 0x8000_0000, 0, CprParity::Even),
        Err(CprError::BadData)
    );
}

#[test]
fn c_int_wrap_of_the_fields() {
    // C's int -1 decodes to a tiny negative latitude and succeeds.
    let (lat, lon) = decode_cpr_airborne(u32::MAX, 0, 0, 0, CprParity::Even).expect("C returns 0");
    assert_eq!(lat.to_bits(), (-4.577_636_718_75e-5_f64).to_bits());
    assert_eq!(lon.to_bits(), 0.0_f64.to_bits());
}

#[test]
fn surface_retry_when_the_pair_straddles_a_latitude_zone() {
    // C returns -1.
    assert_eq!(
        decode_cpr_surface(0.0, 0.0, 61_167, 3_162, 127_130, 47_800, CprParity::Even),
        Err(CprError::Retry)
    );
    assert_eq!(
        decode_cpr_surface(0.0, 0.0, 101_801, 121_612, 8_894, 3_307, CprParity::Even),
        Err(CprError::Retry)
    );
}

#[test]
fn surface_bad_data_needs_a_field_wider_than_17_bits() {
    // C returns -2 for these (no 17-bit input reaches it).
    for (even_lat, odd_lat) in [(0x8000_0000, 0), (0, 0x8000_0000), (0x7fff_ffff, 0)] {
        assert_eq!(
            decode_cpr_surface(0.0, 0.0, even_lat, 0, odd_lat, 0, CprParity::Even),
            Err(CprError::BadData)
        );
    }
}

#[test]
fn relative_retry_vectors() {
    // Latitude out of range: 90 degrees is cell 15, and field 1 is just past it.
    assert_eq!(
        decode_cpr_relative(90.0, 0.0, 1, 0, CprParity::Even, CprKind::Airborne),
        Err(CprError::Retry)
    );
    // ... while field 0 lands exactly on 90 and is accepted.
    assert_eq!(
        decode_cpr_relative(90.0, 0.0, 0, 0, CprParity::Even, CprKind::Airborne),
        Ok((90.0, 0.0))
    );
    // A reference latitude past 270 wraps the result by 360, far from the reference.
    assert_eq!(
        decode_cpr_relative(300.0, 0.0, 0, 0, CprParity::Even, CprKind::Airborne),
        Err(CprError::Retry)
    );
    // A position across the antimeridian is accepted: the check runs on the
    // unwrapped longitude (180.2, within half a cell of a reference at 179),
    // and only then is the result renormalized to -179.79... (Before readsb
    // `a20dff7` the wrap came first, so the check saw -179.8 against 179 --
    // 359 degrees apart -- and rejected it.)
    assert_eq!(
        decode_cpr_relative(
            0.0,
            179.0,
            70_000,
            70_000,
            CprParity::Even,
            CprKind::Airborne
        ),
        Ok((-2.795_654_296_875, -179.792_190_810_381_36))
    );
    // The same position seen from -179 is accepted (-179.79...).
    let (lat, lon) = decode_cpr_relative(
        0.0,
        -179.0,
        70_000,
        70_000,
        CprParity::Even,
        CprKind::Airborne,
    )
    .expect("within half a cell");
    assert_eq!(lat.to_bits(), (-2.795_654_296_875_f64).to_bits());
    assert_eq!(lon.to_bits(), (-179.792_190_810_381_36_f64).to_bits());
}

/// Non-finite reference positions are not real input; these pin what C does
/// with them (checked against `cpr_sweep`) so a change in behaviour is visible.
#[test]
fn non_finite_references_behave_as_c() {
    // NaN longitude: every comparison is false, so the check passes, and the
    // cell index is C's undefined `(int) NaN`: `i32::MIN` on x86-64, 0 on
    // aarch64.
    let (lat, lon) = decode_cpr_relative(
        0.0,
        f64::NAN,
        70_000,
        70_000,
        CprParity::Even,
        CprKind::Airborne,
    )
    .expect("C returns 0");
    assert_eq!(lat.to_bits(), (-2.795_654_296_875_f64).to_bits());
    // The renormalization brings C's -13_103_290_052.334_562 into range.
    #[cfg(target_arch = "x86_64")]
    assert_eq!(lon.to_bits(), 27.665_437_698_364_258_f64.to_bits());
    #[cfg(target_arch = "aarch64")]
    assert_eq!(lon.to_bits(), 3.258_656_647_245_762_5_f64.to_bits());
    // NaN or infinite latitude is out of range on x86-64, where the latitude
    // index is `i32::MIN`.
    #[cfg(target_arch = "x86_64")]
    for reflat in [f64::NAN, f64::INFINITY] {
        assert_eq!(
            decode_cpr_relative(
                reflat,
                0.0,
                70_000,
                70_000,
                CprParity::Even,
                CprKind::Airborne
            ),
            Err(CprError::Retry)
        );
    }
    // On aarch64 `(int) NaN` is 0, so a NaN latitude passes every comparison
    // (they are all false) and decodes with latitude index 0; an infinite
    // one is still more than half a cell from the result.
    #[cfg(target_arch = "aarch64")]
    {
        let (lat, lon) = decode_cpr_relative(
            f64::NAN,
            0.0,
            70_000,
            70_000,
            CprParity::Even,
            CprKind::Airborne,
        )
        .expect("C returns 0");
        assert_eq!(lat.to_bits(), 3.204_345_703_125_f64.to_bits());
        assert_eq!(lon.to_bits(), (-2.843_038_268_008_474_5_f64).to_bits());
        assert_eq!(
            decode_cpr_relative(
                f64::INFINITY,
                0.0,
                70_000,
                70_000,
                CprParity::Even,
                CprKind::Airborne
            ),
            Err(CprError::Retry)
        );
    }
    // A NaN or infinite surface reference longitude gives a NaN longitude.
    for reflon in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        let (lat, lon) =
            decode_cpr_surface(0.0, reflon, 105_730, 9259, 29_693, 8997, CprParity::Even)
                .expect("C returns 0");
        assert_eq!(lat.to_bits(), (-37.790_016_174_316_406_f64).to_bits());
        assert!(lon.is_nan());
    }
}

#[test]
fn error_codes_are_the_c_return_values() {
    assert_eq!(CprError::Retry.as_c(), -1);
    assert_eq!(CprError::BadData.as_c(), -2);
}
