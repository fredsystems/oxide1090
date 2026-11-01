// Copyright (C) 2026 Fred Clausen
// SPDX-License-Identifier: GPL-3.0-or-later
//
// Derived from readsb's cpr.c and cpr.h, which carry:
//
// Part of readsb, a Mode-S/ADSB/TIS message decoder.
//
// cpr.c - Compact Position Reporting decoder and tests
//
// Copyright (c) 2019 Michael Wolf <michael@mictronics.de>
//
// This code is based on a detached fork of dump1090-fa.
//
// Copyright (c) 2014,2015 Oliver Jowett <oliver@mutability.co.uk>
//
// This file incorporates work covered by the following copyright and
// license:
//
// Copyright (C) 2012 by Salvatore Sanfilippo <antirez@gmail.com>
//
// All rights reserved. (BSD-style terms, as in readsb's cpr.c.)

//! The latitude zone functions of `cpr.c`: the number of longitude zones `NL`
//! (a precomputed table from 1090-WP-9-14), `N`, and the longitude cell size.

use crate::types::{CprKind, CprParity};

/// C's `cprNLFunction`: the number of longitude zones at `lat`, 59 at the
/// equator down to 1 at the poles.
///
/// The thresholds are compared with a strict `<`, so a latitude exactly on one
/// belongs to the zone count below it. A NaN fails every comparison and gives
/// one zone. The ladder is C's, including its three jumps (above 30, 44.2, and
/// 60 degrees) that skip the thresholds already known to be below `lat`.
pub(crate) fn nl(lat: f64) -> i32 {
    // The table is symmetric about the equator.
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

/// C's ladder from the first threshold to `L30`, then on through the rest.
fn nl_up_to_30(lat: f64) -> i32 {
    if lat < 10.470_471_30 {
        return 59;
    }
    if lat < 14.828_174_37 {
        return 58;
    }
    if lat < 18.186_263_57 {
        return 57;
    }
    if lat < 21.029_394_93 {
        return 56;
    }
    if lat < 23.545_044_87 {
        return 55;
    }
    if lat < 25.829_247_07 {
        return 54;
    }
    if lat < 27.938_987_10 {
        return 53;
    }
    if lat < 29.911_356_86 {
        return 52;
    }
    nl_above_30(lat)
}

/// C's ladder from label `L30`, then on through the rest.
fn nl_above_30(lat: f64) -> i32 {
    if lat < 31.772_097_08 {
        return 51;
    }
    if lat < 33.539_934_36 {
        return 50;
    }
    if lat < 35.228_995_98 {
        return 49;
    }
    if lat < 36.850_251_08 {
        return 48;
    }
    if lat < 38.412_418_92 {
        return 47;
    }
    if lat < 39.922_566_84 {
        return 46;
    }
    if lat < 41.386_518_32 {
        return 45;
    }
    if lat < 42.809_140_12 {
        return 44;
    }
    if lat < 44.194_549_51 {
        return 43;
    }
    nl_above_44_2(lat)
}

/// C's ladder from label `L442`, then on through the rest.
fn nl_above_44_2(lat: f64) -> i32 {
    if lat < 45.546_267_23 {
        return 42;
    }
    if lat < 46.867_332_52 {
        return 41;
    }
    if lat < 48.160_391_28 {
        return 40;
    }
    if lat < 49.427_764_39 {
        return 39;
    }
    if lat < 50.671_501_66 {
        return 38;
    }
    if lat < 51.893_424_69 {
        return 37;
    }
    if lat < 53.095_161_53 {
        return 36;
    }
    if lat < 54.278_174_72 {
        return 35;
    }
    if lat < 55.443_784_44 {
        return 34;
    }
    if lat < 56.593_187_56 {
        return 33;
    }
    if lat < 57.727_473_54 {
        return 32;
    }
    if lat < 58.847_637_76 {
        return 31;
    }
    if lat < 59.954_592_77 {
        return 30;
    }
    nl_above_60(lat)
}

/// C's ladder from label `L60` to the end.
fn nl_above_60(lat: f64) -> i32 {
    if lat < 61.049_177_74 {
        return 29;
    }
    if lat < 62.132_166_59 {
        return 28;
    }
    if lat < 63.204_274_79 {
        return 27;
    }
    if lat < 64.266_165_23 {
        return 26;
    }
    if lat < 65.318_453_10 {
        return 25;
    }
    if lat < 66.361_710_08 {
        return 24;
    }
    if lat < 67.396_467_74 {
        return 23;
    }
    if lat < 68.423_220_22 {
        return 22;
    }
    if lat < 69.442_426_31 {
        return 21;
    }
    if lat < 70.454_510_75 {
        return 20;
    }
    if lat < 71.459_864_73 {
        return 19;
    }
    if lat < 72.458_845_45 {
        return 18;
    }
    if lat < 73.451_774_42 {
        return 17;
    }
    if lat < 74.438_934_16 {
        return 16;
    }
    if lat < 75.420_562_57 {
        return 15;
    }
    if lat < 76.396_843_91 {
        return 14;
    }
    if lat < 77.367_894_61 {
        return 13;
    }
    if lat < 78.333_740_83 {
        return 12;
    }
    if lat < 79.294_282_25 {
        return 11;
    }
    if lat < 80.249_232_13 {
        return 10;
    }
    if lat < 81.198_013_49 {
        return 9;
    }
    if lat < 82.139_569_81 {
        return 8;
    }
    if lat < 83.071_994_45 {
        return 7;
    }
    if lat < 83.991_735_63 {
        return 6;
    }
    if lat < 84.891_661_91 {
        return 5;
    }
    if lat < 85.755_416_21 {
        return 4;
    }
    if lat < 86.535_369_98 {
        return 3;
    }
    if lat < 87.0 {
        return 2;
    }
    1
}

/// C's `cprNFunction`: the number of longitude zones for a parity, at least 1.
pub(crate) fn n(lat: f64, parity: CprParity) -> i32 {
    let nl = nl(lat)
        - match parity {
            CprParity::Even => 0,
            CprParity::Odd => 1,
        };
    nl.max(1)
}

/// C's `cprDlonFunction`: the width in degrees of a longitude zone.
pub(crate) fn dlon(lat: f64, parity: CprParity, kind: CprKind) -> f64 {
    let span = match kind {
        CprKind::Airborne => 360.0,
        CprKind::Surface => 90.0,
    };
    span / f64::from(n(lat, parity))
}

#[cfg(test)]
mod tests {
    use super::{dlon, n, nl};
    use crate::types::{CprKind, CprParity};

    /// Every threshold of C's `cprNLFunction` with the zone count just below it
    /// (the count for latitudes strictly less than the threshold), written out
    /// separately from the ladder.
    const THRESHOLDS: [(f64, i32); 58] = [
        (10.470_471_30, 59),
        (14.828_174_37, 58),
        (18.186_263_57, 57),
        (21.029_394_93, 56),
        (23.545_044_87, 55),
        (25.829_247_07, 54),
        (27.938_987_10, 53),
        (29.911_356_86, 52),
        (31.772_097_08, 51),
        (33.539_934_36, 50),
        (35.228_995_98, 49),
        (36.850_251_08, 48),
        (38.412_418_92, 47),
        (39.922_566_84, 46),
        (41.386_518_32, 45),
        (42.809_140_12, 44),
        (44.194_549_51, 43),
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
    ];

    #[test]
    fn every_threshold_and_its_neighbours() {
        for (threshold, below) in THRESHOLDS {
            for sign in [1.0, -1.0] {
                // Strictly below the threshold: the count for the band.
                assert_eq!(nl(sign * threshold.next_down()), below, "{threshold}");
                // On the threshold (strict `<`) and above it: one fewer.
                assert_eq!(nl(sign * threshold), below - 1, "{threshold}");
                assert_eq!(nl(sign * threshold.next_up()), below - 1, "{threshold}");
            }
        }
    }

    #[test]
    fn bands_between_thresholds() {
        for pair in THRESHOLDS.windows(2) {
            let [(low, _), (high, below_high)] = [pair[0], pair[1]];
            let middle = f64::midpoint(low, high);
            assert_eq!(nl(middle), below_high);
        }
    }

    #[test]
    fn extremes() {
        assert_eq!(nl(0.0), 59);
        assert_eq!(nl(-0.0), 59);
        assert_eq!(nl(90.0), 1);
        assert_eq!(nl(-90.0), 1);
        assert_eq!(nl(87.0_f64.next_down()), 2);
        assert_eq!(nl(87.0), 1);
        assert_eq!(nl(1e300), 1);
        assert_eq!(nl(f64::INFINITY), 1);
        assert_eq!(nl(f64::NEG_INFINITY), 1);
    }

    #[test]
    fn nan_is_one_zone() {
        assert_eq!(nl(f64::NAN), 1);
        assert_eq!(nl(-f64::NAN), 1);
    }

    #[test]
    fn entry_bounds_agree_with_a_plain_scan() {
        // The ladder jumps straight to the 30, 44.2, and 60 degree rungs; check
        // the latitudes either side of each jump against the table.
        for lat in [
            30.0,
            30.0_f64.next_up(),
            44.2,
            44.2_f64.next_up(),
            44.2_f64.next_down(),
            60.0,
            60.0_f64.next_up(),
            60.0_f64.next_down(),
        ] {
            let expected = THRESHOLDS
                .iter()
                .find(|(threshold, _)| lat < *threshold)
                .map_or(1, |(_, below)| *below);
            assert_eq!(nl(lat), expected, "{lat}");
        }
    }

    #[test]
    fn n_is_nl_minus_one_for_odd_and_at_least_one() {
        assert_eq!(n(0.0, CprParity::Even), 59);
        assert_eq!(n(0.0, CprParity::Odd), 58);
        assert_eq!(n(89.0, CprParity::Even), 1);
        assert_eq!(n(89.0, CprParity::Odd), 1);
        assert_eq!(n(86.9, CprParity::Even), 2);
        assert_eq!(n(86.9, CprParity::Odd), 1);
    }

    #[test]
    fn dlon_divides_the_span_by_n() {
        assert!((dlon(0.0, CprParity::Even, CprKind::Airborne) - 360.0 / 59.0).abs() < 1e-12);
        assert!((dlon(0.0, CprParity::Odd, CprKind::Airborne) - 360.0 / 58.0).abs() < 1e-12);
        assert!((dlon(0.0, CprParity::Even, CprKind::Surface) - 90.0 / 59.0).abs() < 1e-12);
        assert!((dlon(89.0, CprParity::Odd, CprKind::Airborne) - 360.0).abs() < 1e-12);
    }
}
