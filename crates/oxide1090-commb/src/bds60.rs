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

//! BDS 6,0: heading and speed report.

use oxide1090_modes_message::{AltitudeUnit, CommBFormat, HeadingType, ModesMessage};

use crate::convert::{int_from, narrow};
use crate::field::{Mb, bit, bits};
use crate::store::Store;

/// What a BDS 6,0 payload carries. The heading, indicated airspeed, and Mach
/// status bits are all required by the scoring gate, so those three are
/// always present.
struct HeadingSpeed {
    /// Magnetic heading, degrees.
    heading: f32,
    /// Indicated airspeed, knots.
    ias: u32,
    /// Mach number (a `float` in C, stored widened to `double`).
    mach: f32,
    /// Barometric altitude rate, feet/minute, if its status bit is set.
    baro_rate: Option<i32>,
    /// Inertial vertical rate, feet/minute, if its status bit is set.
    inertial_rate: Option<i32>,
}

/// `decodeBDS60`: up to 56, rejecting (0) any status bit missing from the
/// required fields and any value out of range. Consults the message's DF20
/// pressure altitude for an IAS/Mach consistency check.
pub(crate) fn decode(mm: &mut ModesMessage, storing: Store) -> i32 {
    let Some((report, mut score)) = evaluate(mm.mb) else {
        return 0;
    };

    // IAS vs Mach consistency at the pressure altitude carried by DF20 (ISA, CAS ~ IAS).
    // A BDS 5,0 misclassified as 6,0 (or bit errors) fails this even when every
    // field is individually within range.
    if mm.baro_alt_valid
        && mm.baro_alt_unit == AltitudeUnit::Feet
        && mm.baro_alt > -1500
        && mm.baro_alt < 60000
        && calibrated_airspeed_disagrees(mm.baro_alt, report.mach, report.ias)
    {
        score -= 12;
    }

    if let (Some(baro_rate), Some(inertial_rate)) = (report.baro_rate, report.inertial_rate)
        && (baro_rate - inertial_rate).abs() > 2000
    {
        score -= 12;
    }

    if storing.is_yes() {
        store_report(mm, &report);
    }

    score
}

/// The range-checking half of C's `decodeBDS60`, up to the penalties that
/// depend on the message; `None` is C's `return 0`.
///
/// C also tests `heading_valid`, `ias_valid`, and `mach_valid` again below its
/// gate; those tests are always true there, so only their live arms are kept.
fn evaluate(mb: Mb) -> Option<(HeadingSpeed, i32)> {
    let heading_valid = bit::<1>(mb);
    let heading_sign = bit::<2>(mb);
    let heading_raw = bits::<3, 12>(mb);

    let ias_valid = bit::<13>(mb);
    let ias_raw = bits::<14, 23>(mb);

    let mach_valid = bit::<24>(mb);
    let mach_raw = bits::<25, 34>(mb);

    let baro_rate_valid = bit::<35>(mb);
    let baro_rate_sign = bit::<36>(mb);
    let baro_rate_raw = bits::<37, 45>(mb);

    let inertial_rate_valid = bit::<46>(mb);
    let inertial_rate_sign = bit::<47>(mb);
    let inertial_rate_raw = bits::<48, 56>(mb);

    if !heading_valid || !ias_valid || !mach_valid || (!baro_rate_valid && !inertial_rate_valid) {
        return None;
    }

    let mut score = 12;

    let mut heading = narrow(f64::from(heading_raw) * 90.0 / 512.0);
    if heading_sign {
        heading = narrow(f64::from(heading) + 180.0);
    }

    // `ias_valid` is set, so a zero raw value is the "valid but zero" reject.
    let ias = ias_raw;
    if ias_raw != 0 && (50..=700).contains(&ias) {
        score += 11;
    } else {
        return None;
    }

    // `mach_raw * 2.048 / 512` computes in double, then narrows to the float.
    let mach = narrow(f64::from(mach_raw) * 2.048 / 512.0);
    if mach_raw != 0 && (0.1..=0.9).contains(&f64::from(mach)) {
        score += 11;
    } else {
        return None;
    }

    let (baro_rate, baro_rate_score) =
        vertical_rate(baro_rate_valid, baro_rate_sign, baro_rate_raw)?;
    let (inertial_rate, inertial_rate_score) =
        vertical_rate(inertial_rate_valid, inertial_rate_sign, inertial_rate_raw)?;
    score += baro_rate_score + inertial_rate_score;

    Some((
        HeadingSpeed {
            heading,
            ias,
            mach,
            baro_rate,
            inertial_rate,
        },
        score,
    ))
}

/// One vertical rate: its value if the status bit is set, and its score.
/// `None` rejects an implausible rate or a raw value without its status bit.
fn vertical_rate(valid: bool, sign: bool, raw: u32) -> Option<(Option<i32>, i32)> {
    if valid {
        let mut rate = int_from(raw * 32);
        if sign {
            rate -= 16384;
        }

        if (-6000..=6000).contains(&rate) {
            Some((Some(rate), 11))
        } else {
            None
        }
    } else if raw == 0 {
        Some((None, 1))
    } else {
        None
    }
}

/// Whether the calibrated airspeed implied by the Mach number at the given
/// pressure altitude (ISA atmosphere) differs from the indicated airspeed by
/// more than 25 knots.
///
/// Every operation is C's, in C's order, in double: the altitude is an
/// `int` converted to double, the Mach number (a `float`) is promoted, and
/// `pow`, `exp`, `sqrt`, and `fabs` are the libm functions.
#[expect(
    clippy::suboptimal_flops,
    reason = "C multiplies and adds separately (no FMA contraction); mul_add rounds once and would change the result near the 25 knot threshold"
)]
fn calibrated_airspeed_disagrees(altitude_feet: i32, mach: f32, ias: u32) -> bool {
    let h_m = f64::from(altitude_feet) * 0.3048;
    let p_ratio = if h_m <= 11000.0 {
        (1.0 - 2.25577e-5 * h_m).powf(5.25588)
    } else {
        0.22336 * (-(h_m - 11000.0) / 6341.62).exp()
    };
    let mach = f64::from(mach);
    let qc_p0 = p_ratio * ((1.0 + 0.2 * mach * mach).powf(3.5) - 1.0);
    let cas = 661.47 * (5.0 * ((qc_p0 + 1.0).powf(2.0 / 7.0) - 1.0)).sqrt();
    (cas - f64::from(ias)).abs() > 25.0
}

/// The `store` half of C's `decodeBDS60`.
fn store_report(mm: &mut ModesMessage, report: &HeadingSpeed) {
    mm.commb_format = CommBFormat::HeadingSpeed;

    mm.heading_valid = true;
    mm.heading = report.heading;
    mm.heading_type = HeadingType::Magnetic;

    mm.ias_valid = true;
    mm.ias = report.ias;

    mm.mach_valid = true;
    mm.mach = f64::from(report.mach);

    if let Some(rate) = report.baro_rate {
        mm.baro_rate_valid = true;
        mm.baro_rate = rate;
    }

    if let Some(rate) = report.inertial_rate {
        // INS-derived data is treated as a "geometric rate" / "geometric altitude"
        // elsewhere, so do the same here.
        mm.geom_rate_valid = true;
        mm.geom_rate = rate;
    }
}

#[cfg(test)]
mod tests {
    use oxide1090_modes_message::{AltitudeUnit, CommBFormat, HeadingType, ModesMessage};

    use super::{calibrated_airspeed_disagrees, decode};
    use crate::convert::narrow;
    use crate::field::{Mb, put};
    use crate::store::Store;

    fn message(mb: Mb) -> ModesMessage {
        ModesMessage {
            mb,
            ..ModesMessage::default()
        }
    }

    /// A payload with the three required status bits set and a barometric
    /// rate of 0 (status set); `ias` in knots, `mach_raw` in 2.048/512 units.
    fn payload(heading_raw: u32, ias: u32, mach_raw: u32) -> Mb {
        let mut mb = [0; 7];
        put(&mut mb, 1, 1, 1);
        put(&mut mb, 3, 12, heading_raw);
        put(&mut mb, 13, 13, 1);
        put(&mut mb, 14, 23, ias);
        put(&mut mb, 24, 24, 1);
        put(&mut mb, 25, 34, mach_raw);
        put(&mut mb, 35, 35, 1);
        mb
    }

    #[test]
    fn known_payload_decodes() {
        // 8F39F91A7E27C4, checked against the C reference.
        let mut mm = message([0x8f, 0x39, 0xf9, 0x1a, 0x7e, 0x27, 0xc4]);
        let score = decode(&mut mm, Store::No);
        assert!(score > 0);
        assert_eq!(decode(&mut mm, Store::Yes), score);
        assert_eq!(mm.commb_format, CommBFormat::HeadingSpeed);
        assert_eq!(mm.heading_type, HeadingType::Magnetic);
        assert!(mm.heading_valid && mm.ias_valid && mm.mach_valid);
        assert_eq!(score, 56);
        assert_eq!(mm.ias, 252);
        assert_eq!(mm.baro_rate, -1920);
        assert_eq!(mm.geom_rate, -1920);
        assert_eq!(mm.heading.to_bits(), 42.714_844_f32.to_bits());
        assert_eq!(mm.mach.to_bits(), f64::from(0.42_f32).to_bits());
    }

    #[test]
    fn missing_required_status_bit_rejects() {
        for status in [1, 13, 24] {
            let mut mb = payload(100, 300, 200);
            put(&mut mb, status, status, 0);
            assert_eq!(decode(&mut message(mb), Store::No), 0, "bit {status}");
        }
        // Neither vertical rate present.
        let mut mb = payload(100, 300, 200);
        put(&mut mb, 35, 35, 0);
        assert_eq!(decode(&mut message(mb), Store::No), 0);
    }

    #[test]
    fn heading_is_scaled_and_signed_in_double_then_narrowed() {
        let mut mm = message(payload(256, 300, 200));
        assert!(decode(&mut mm, Store::Yes) > 0);
        assert_eq!(mm.heading.to_bits(), 45.0_f32.to_bits());
        let mut mb = payload(256, 300, 200);
        put(&mut mb, 2, 2, 1);
        let mut mm = message(mb);
        assert!(decode(&mut mm, Store::Yes) > 0);
        assert_eq!(mm.heading.to_bits(), 225.0_f32.to_bits());
    }

    #[test]
    fn mach_is_narrowed_to_float_before_it_is_widened_and_stored() {
        let mut mm = message(payload(0, 300, 200));
        assert!(decode(&mut mm, Store::Yes) > 0);
        let expected = f64::from(narrow(f64::from(200_u32) * 2.048 / 512.0));
        assert_eq!(mm.mach.to_bits(), expected.to_bits());
        assert_ne!(mm.mach.to_bits(), (200.0 * 2.048 / 512.0_f64).to_bits());
    }

    #[test]
    fn speed_ranges_are_checked() {
        assert!(decode(&mut message(payload(0, 50, 200)), Store::No) > 0);
        assert!(decode(&mut message(payload(0, 700, 200)), Store::No) > 0);
        assert_eq!(decode(&mut message(payload(0, 49, 200)), Store::No), 0);
        assert_eq!(decode(&mut message(payload(0, 701, 200)), Store::No), 0);
        assert_eq!(decode(&mut message(payload(0, 0, 200)), Store::No), 0);
        // Mach 0.1 is raw 25 (0.1 exactly in float promoted to double is above
        // 0.1, so raw 25 is accepted); raw 24 is below the range.
        assert!(decode(&mut message(payload(0, 300, 25)), Store::No) > 0);
        assert_eq!(decode(&mut message(payload(0, 300, 24)), Store::No), 0);
        assert_eq!(decode(&mut message(payload(0, 300, 0)), Store::No), 0);
        assert_eq!(decode(&mut message(payload(0, 300, 226)), Store::No), 0);
    }

    #[test]
    fn vertical_rates_are_signed_and_ranged() {
        // Baro rate raw 100 -> 3,200 ft/min.
        let mut mb = payload(0, 300, 200);
        put(&mut mb, 37, 45, 100);
        let mut mm = message(mb);
        assert!(decode(&mut mm, Store::Yes) > 0);
        assert_eq!(mm.baro_rate, 3200);
        assert!(mm.baro_rate_valid);
        assert!(!mm.geom_rate_valid);
        // Sign set with raw 400: 12,800 - 16,384 = -3,584.
        put(&mut mb, 36, 36, 1);
        put(&mut mb, 37, 45, 400);
        let mut mm = message(mb);
        assert!(decode(&mut mm, Store::Yes) > 0);
        assert_eq!(mm.baro_rate, -3584);
        // 6,016 ft/min is out of range.
        put(&mut mb, 36, 36, 0);
        put(&mut mb, 37, 45, 188);
        assert_eq!(decode(&mut message(mb), Store::No), 0);
        // A raw value without its status bit rejects.
        let mut mb = payload(0, 300, 200);
        put(&mut mb, 48, 56, 1);
        assert_eq!(decode(&mut message(mb), Store::No), 0);
    }

    #[test]
    fn inertial_rate_is_stored_as_the_geometric_rate() {
        let mut mb = payload(0, 300, 200);
        put(&mut mb, 46, 46, 1);
        put(&mut mb, 48, 56, 50);
        let mut mm = message(mb);
        assert!(decode(&mut mm, Store::Yes) > 0);
        assert!(mm.geom_rate_valid);
        assert_eq!(mm.geom_rate, 1600);
    }

    #[test]
    fn baro_and_inertial_rates_that_disagree_are_penalised() {
        let mut mb = payload(0, 300, 200);
        put(&mut mb, 46, 46, 1);
        let agree = decode(&mut message(mb), Store::No);
        put(&mut mb, 37, 45, 100); // 3,200 vs 0: a difference above 2,000.
        let disagree = decode(&mut message(mb), Store::No);
        assert_eq!(agree - disagree, 12);
    }

    #[test]
    fn airspeed_check_needs_a_feet_pressure_altitude_in_range() {
        // Mach 0.4 (raw 100 is 0.4 exactly) at sea level is about 265 kt CAS.
        let mb = payload(0, 100, 100);
        let base = decode(&mut message(mb), Store::No);
        let with_altitude = |valid: bool, altitude: i32, unit: AltitudeUnit| {
            let mut mm = message(mb);
            mm.baro_alt_valid = valid;
            mm.baro_alt = altitude;
            mm.baro_alt_unit = unit;
            decode(&mut mm, Store::No)
        };
        // IAS 100 kt against ~265 kt CAS: penalised.
        assert_eq!(with_altitude(true, 0, AltitudeUnit::Feet), base - 12);
        // The check is skipped without a valid, in-range altitude in feet.
        assert_eq!(with_altitude(false, 0, AltitudeUnit::Feet), base);
        assert_eq!(with_altitude(true, 0, AltitudeUnit::Meters), base);
        assert_eq!(with_altitude(true, -1500, AltitudeUnit::Feet), base);
        assert_eq!(with_altitude(true, 60000, AltitudeUnit::Feet), base);
        assert_eq!(with_altitude(true, 59999, AltitudeUnit::Feet), base - 12);
        assert_eq!(with_altitude(true, -1499, AltitudeUnit::Feet), base - 12);
    }

    #[test]
    fn calibrated_airspeed_follows_the_isa_model() {
        // Mach 0.4 at sea level: ~264.6 kt.
        assert!(!calibrated_airspeed_disagrees(0, 0.4, 265));
        assert!(calibrated_airspeed_disagrees(0, 0.4, 100));
        // Mach 0.8 at 35,000 ft (above the tropopause): ~272 kt.
        assert!(!calibrated_airspeed_disagrees(35000, 0.8, 272));
        assert!(!calibrated_airspeed_disagrees(35000, 0.8, 296));
        assert!(calibrated_airspeed_disagrees(35000, 0.8, 297));
        assert!(calibrated_airspeed_disagrees(35000, 0.8, 200));
    }
}
