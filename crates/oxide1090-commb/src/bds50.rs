// Copyright (C) 2026 Fred Clausen
// SPDX-License-Identifier: GPL-3.0-or-later
//
// Derived from readsb's comm_b.c, which carries:
//
// Part of readsb, a Mode-S/ADSB/TIS message decoder.
//
// comm_b.c: Comm-B message decoding
//
// Copyright (c) 2019 Michael Wolf <michael@mictronics.de>
//
// This code is based on a detached fork of dump1090-fa.
//
// Copyright (c) 2017 FlightAware, LLC
// Copyright (c) 2017 Oliver Jowett <oliver@mutability.co.uk>
//
// This file is free software: you can redistribute it and/or modify
// it under the terms of the GNU General Public License as published by
// the Free Software Foundation, either version 3 of the License, or
// any later version.
//
// This file is distributed in the hope that it will be useful, but
// WITHOUT ANY WARRANTY; without even the implied warranty of
// MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the GNU
// General Public License for more details.
//
// You should have received a copy of the GNU General Public License
// along with this program.  If not, see <http://www.gnu.org/licenses/>.

//! BDS 5,0: track and turn report.

use std::f64::consts::PI;

use oxide1090_modes_message::{CommBFormat, HeadingType, ModesMessage};

use crate::convert::{float_from, int_from, narrow};
use crate::field::{Mb, bit, bits};
use crate::store::Store;

/// What a BDS 5,0 payload carries. The roll, track, ground speed, and true
/// airspeed status bits are all required by the scoring gate, so those four
/// are always present.
struct TrackTurn {
    /// Roll angle, degrees, negative is left.
    roll: f32,
    /// Ground track, degrees.
    track: f32,
    /// Ground speed, knots.
    gs: u32,
    /// Track angle rate, degrees/second, if its status bit is set.
    track_rate: Option<f32>,
    /// True airspeed, knots.
    tas: u32,
}

/// `decodeBDS50`: up to 56, rejecting (0) any status bit missing from the
/// four required fields and any value out of range.
pub(crate) fn decode(mm: &mut ModesMessage, storing: Store) -> i32 {
    let Some((report, score)) = evaluate(mm.mb) else {
        return 0;
    };

    if storing.is_yes() {
        store_report(mm, &report);
    }

    score
}

/// The scoring half of C's `decodeBDS50`; `None` is C's `return 0`.
///
/// C also tests `roll_valid`, `track_valid`, `gs_valid`, and `tas_valid`
/// again below its gate; those tests are always true there, so only their
/// live arms are kept.
fn evaluate(mb: Mb) -> Option<(TrackTurn, i32)> {
    let roll_valid = bit::<1>(mb);
    let roll_sign = bit::<2>(mb);
    let roll_raw = bits::<3, 11>(mb);

    let track_valid = bit::<12>(mb);
    let track_sign = bit::<13>(mb);
    let track_raw = bits::<14, 23>(mb);

    let gs_valid = bit::<24>(mb);
    let gs_raw = bits::<25, 34>(mb);

    let track_rate_valid = bit::<35>(mb);
    let track_rate_sign = bit::<36>(mb);
    let track_rate_raw = bits::<37, 45>(mb);

    let tas_valid = bit::<46>(mb);
    let tas_raw = bits::<47, 56>(mb);

    if !roll_valid || !track_valid || !gs_valid || !tas_valid {
        return None;
    }

    let mut score = 0;

    // `float roll = roll_raw * 45.0 / 256.0;` computes in double, then narrows;
    // `roll -= 90.0` does the same.
    let mut roll = narrow(f64::from(roll_raw) * 45.0 / 256.0);
    if roll_sign {
        roll = narrow(f64::from(roll) - 90.0);
    }
    if (-40.0..40.0).contains(&roll) {
        score += 11;
    } else {
        return None;
    }

    score += 12;
    let mut track = narrow(f64::from(track_raw) * 90.0 / 512.0);
    if track_sign {
        track = narrow(f64::from(track) + 180.0);
    }

    // `gs_valid` is set, so a zero raw value is the "valid but zero" reject.
    let gs = gs_raw * 2;
    if gs_raw != 0 && (50..=700).contains(&gs) {
        score += 11;
    } else {
        return None;
    }

    let track_rate = if track_rate_valid {
        let mut rate = narrow(f64::from(track_rate_raw) * 8.0 / 256.0);
        if track_rate_sign {
            // `track_rate -= 16;` converts the int to float: a float subtraction.
            rate -= 16.0;
        }

        if (-10.0..=10.0).contains(&rate) {
            score += 11;
        } else {
            return None;
        }
        Some(rate)
    } else if track_rate_raw == 0 && !track_rate_sign {
        score += 1;
        None
    } else {
        return None;
    };

    let tas = tas_raw * 2;
    if tas_raw != 0 && (50..=700).contains(&tas) {
        score += 11;
    } else {
        return None;
    }

    // small penalty for inconsistent data
    if (int_from(gs) - int_from(tas)).abs() > 150 {
        score -= 6;
    }

    // compute the theoretical turn rate and compare to track angle rate
    if tas > 0
        && let Some(rate) = track_rate
        && turn_rate_disagrees(roll, tas, rate)
    {
        score -= 6;
    }

    Some((
        TrackTurn {
            roll,
            track,
            gs,
            track_rate,
            tas,
        },
        score,
    ))
}

/// Whether the turn rate implied by the roll angle and true airspeed differs
/// from the reported track angle rate by more than 2 degrees/second.
///
/// The roll (a `float`) is promoted to double, `tan` is libm's, and the
/// operation order is C's: `68625 * tan(roll * M_PI / 180.0) / (tas * 20 * M_PI)`.
#[expect(
    clippy::suboptimal_flops,
    reason = "C computes `roll * M_PI / 180.0` in that order; to_radians multiplies by a precomputed PI / 180 and would round differently"
)]
fn turn_rate_disagrees(roll: f32, tas: u32, track_rate: f32) -> bool {
    let tangent = (f64::from(roll) * PI / 180.0).tan();
    let turn_rate = 68625.0 * tangent / (f64::from(tas * 20) * PI);
    let delta = (turn_rate - f64::from(track_rate)).abs();
    delta > 2.0
}

/// The `store` half of C's `decodeBDS50`.
fn store_report(mm: &mut ModesMessage, report: &TrackTurn) {
    mm.commb_format = CommBFormat::TrackTurn;

    mm.roll_valid = true;
    mm.roll = report.roll;

    mm.heading_valid = true;
    mm.heading = report.track;
    mm.heading_type = HeadingType::GroundTrack;

    mm.gs_valid = true;
    let gs = float_from(report.gs);
    mm.gs.v0 = gs;
    mm.gs.v2 = gs;
    mm.gs.selected = gs;

    if let Some(rate) = report.track_rate {
        mm.track_rate_valid = true;
        mm.track_rate = rate;
    }

    mm.tas_valid = true;
    mm.tas = report.tas;
}

#[cfg(test)]
mod tests {
    use oxide1090_modes_message::{CommBFormat, HeadingType, ModesMessage};

    use super::decode;
    use crate::field::{Mb, put};
    use crate::store::Store;

    fn message(mb: Mb) -> ModesMessage {
        ModesMessage {
            mb,
            ..ModesMessage::default()
        }
    }

    /// A payload with all four required status bits set; `track_rate` is
    /// `Some((sign, raw))` to set the optional field.
    fn payload(roll: (u32, u32), gs: u32, tas: u32, track_rate: Option<(u32, u32)>) -> Mb {
        let mut mb = [0; 7];
        put(&mut mb, 1, 1, 1);
        put(&mut mb, 2, 2, roll.0);
        put(&mut mb, 3, 11, roll.1);
        put(&mut mb, 12, 12, 1);
        put(&mut mb, 13, 13, 0);
        put(&mut mb, 14, 23, 256);
        put(&mut mb, 24, 24, 1);
        put(&mut mb, 25, 34, gs);
        if let Some((sign, raw)) = track_rate {
            put(&mut mb, 35, 35, 1);
            put(&mut mb, 36, 36, sign);
            put(&mut mb, 37, 45, raw);
        }
        put(&mut mb, 46, 46, 1);
        put(&mut mb, 47, 56, tas);
        mb
    }

    #[test]
    fn known_payload_decodes() {
        // 81951536E024D4, checked against the C reference.
        let mut mm = message([0x81, 0x95, 0x15, 0x36, 0xe0, 0x24, 0xd4]);
        let score = decode(&mut mm, Store::No);
        assert!(score > 0);
        assert_eq!(decode(&mut mm, Store::Yes), score);
        assert_eq!(mm.commb_format, CommBFormat::TrackTurn);
        assert!(mm.roll_valid && mm.heading_valid && mm.gs_valid && mm.tas_valid);
        assert_eq!(mm.heading_type, HeadingType::GroundTrack);
    }

    #[test]
    fn missing_required_status_bit_rejects() {
        for status in [1, 12, 24, 46] {
            let mut mb = payload((0, 0), 200, 200, None);
            put(&mut mb, status, status, 0);
            assert_eq!(decode(&mut message(mb), Store::No), 0, "bit {status}");
        }
    }

    #[test]
    fn roll_is_scaled_and_signed_in_double_then_narrowed() {
        // raw 128 -> 22.5 degrees right; sign set -> 22.5 - 90 = -67.5, out of range.
        let mut mm = message(payload((0, 128), 200, 200, None));
        assert!(decode(&mut mm, Store::Yes) > 0);
        assert_eq!(mm.roll.to_bits(), 22.5_f32.to_bits());
        assert_eq!(
            decode(&mut message(payload((1, 128), 200, 200, None)), Store::No),
            0
        );
        // Sign set with raw 450: 450 * 45 / 256 - 90 = -10.8984375.
        let mut mm = message(payload((1, 450), 200, 200, None));
        assert!(decode(&mut mm, Store::Yes) > 0);
        assert_eq!(mm.roll.to_bits(), (-10.898_437_5_f32).to_bits());
    }

    #[test]
    fn roll_range_is_half_open() {
        // roll = raw * 45 / 256 (minus 90 with the sign set) never lands on
        // exactly 40 or -40, so check the raws either side of each bound.
        let score = |sign, raw| {
            decode(
                &mut message(payload((sign, raw), 200, 200, None)),
                Store::No,
            )
        };
        assert!(score(0, 227) > 0); // 39.9
        assert_eq!(score(0, 228), 0); // 40.08
        assert_eq!(score(1, 284), 0); // -40.08
        assert!(score(1, 285) > 0); // -39.9
    }

    #[test]
    fn ground_speed_and_airspeed_are_ranged_and_penalised() {
        // gs raw 25 -> 50 kt and tas raw 25 -> 50 kt: the minimum accepted.
        assert!(decode(&mut message(payload((0, 0), 25, 25, None)), Store::No) > 0);
        assert_eq!(
            decode(&mut message(payload((0, 0), 24, 100, None)), Store::No),
            0
        );
        assert_eq!(
            decode(&mut message(payload((0, 0), 351, 100, None)), Store::No),
            0
        );
        assert_eq!(
            decode(&mut message(payload((0, 0), 0, 100, None)), Store::No),
            0
        );
        assert_eq!(
            decode(&mut message(payload((0, 0), 100, 0, None)), Store::No),
            0
        );
        // 11 (roll) + 12 (track) + 11 (gs) + 1 (no track rate) + 11 (tas).
        assert_eq!(
            decode(&mut message(payload((0, 0), 100, 100, None)), Store::No),
            46
        );
        // |gs - tas| = 400 - 100 > 150: -6.
        assert_eq!(
            decode(&mut message(payload((0, 0), 200, 50, None)), Store::No),
            40
        );
        // |gs - tas| = 150 is not penalised.
        assert_eq!(
            decode(&mut message(payload((0, 0), 100, 175, None)), Store::No),
            46
        );
    }

    #[test]
    fn track_rate_without_its_status_bit_must_be_zero() {
        let mut mb = payload((0, 0), 100, 100, None);
        put(&mut mb, 37, 45, 1);
        assert_eq!(decode(&mut message(mb), Store::No), 0);
        let mut mb = payload((0, 0), 100, 100, None);
        put(&mut mb, 36, 36, 1);
        assert_eq!(decode(&mut message(mb), Store::No), 0);
    }

    #[test]
    fn track_rate_is_signed_in_float_and_ranged() {
        // raw 0, positive: 0 deg/s, consistent with zero roll: 11 points.
        let mut mm = message(payload((0, 0), 100, 100, Some((0, 0))));
        assert_eq!(decode(&mut mm, Store::Yes), 11 + 12 + 11 + 11 + 11);
        assert!(mm.track_rate_valid);
        assert_eq!(mm.track_rate.to_bits(), 0.0_f32.to_bits());
        // sign set, raw 480: 480 * 8 / 256 - 16 = -1.0.
        let mut mm = message(payload((0, 0), 100, 100, Some((1, 480))));
        assert!(decode(&mut mm, Store::Yes) > 0);
        assert_eq!(mm.track_rate.to_bits(), (-1.0_f32).to_bits());
        // 11 deg/s is out of range.
        assert_eq!(
            decode(
                &mut message(payload((0, 0), 100, 100, Some((0, 367)))),
                Store::No
            ),
            0
        );
    }

    #[test]
    fn turn_rate_inconsistent_with_roll_is_penalised() {
        // Zero roll implies a zero turn rate; a 5 deg/s track rate (raw 160) is off by more than 2.
        let consistent = decode(
            &mut message(payload((0, 0), 100, 100, Some((0, 0)))),
            Store::No,
        );
        let inconsistent = decode(
            &mut message(payload((0, 0), 100, 100, Some((0, 160)))),
            Store::No,
        );
        assert_eq!(consistent - inconsistent, 6);
    }

    #[test]
    fn ground_speed_is_stored_in_all_three_slots() {
        let mut mm = message(payload((0, 0), 100, 150, None));
        assert!(decode(&mut mm, Store::Yes) > 0);
        assert_eq!(mm.gs.v0.to_bits(), 200.0_f32.to_bits());
        assert_eq!(mm.gs.v2.to_bits(), 200.0_f32.to_bits());
        assert_eq!(mm.gs.selected.to_bits(), 200.0_f32.to_bits());
        assert_eq!(mm.tas, 300);
        assert!(!mm.track_rate_valid);
    }
}
