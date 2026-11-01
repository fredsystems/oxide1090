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

//! BDS 4,0: selected vertical intention.

use oxide1090_modes_message::{CommBFormat, ModesMessage, NavAltitudeSource, NavModes};

use crate::convert::narrow;
use crate::field::{Mb, bit, bits};
use crate::store::Store;

/// What a BDS 4,0 payload carries, for the fields whose status bit is set.
struct VerticalIntent {
    /// MCP/FCU selected altitude, feet.
    mcp_altitude: Option<u32>,
    /// FMS selected altitude, feet.
    fms_altitude: Option<u32>,
    /// Barometric pressure setting, millibars.
    qnh: Option<f32>,
    /// The raw 3-bit mode field.
    modes: Option<u32>,
    /// The raw 2-bit altitude source field.
    source: Option<u32>,
}

/// `decodeBDS40`: scores 1 per absent field and up to 13 per plausible one,
/// rejecting (0) any inconsistent or out-of-range field.
pub(crate) fn decode(mm: &mut ModesMessage, storing: Store) -> i32 {
    let Some((intent, score)) = evaluate(mm.mb) else {
        return 0;
    };

    if storing.is_yes() {
        store_intent(mm, &intent);
    }

    score
}

/// The scoring half of C's `decodeBDS40`; `None` is C's `return 0`.
fn evaluate(mb: Mb) -> Option<(VerticalIntent, i32)> {
    let mcp_valid = bit::<1>(mb);
    let mcp_raw = bits::<2, 13>(mb);
    let fms_valid = bit::<14>(mb);
    let fms_raw = bits::<15, 26>(mb);
    let baro_valid = bit::<27>(mb);
    let baro_raw = bits::<28, 39>(mb);
    let reserved_1 = bits::<40, 47>(mb);
    let mode_valid = bit::<48>(mb);
    let mode_raw = bits::<49, 51>(mb);
    let reserved_2 = bits::<52, 53>(mb);
    let source_valid = bit::<54>(mb);
    let source_raw = bits::<55, 56>(mb);

    if !mcp_valid && !fms_valid && !baro_valid && !mode_valid && !source_valid {
        return None;
    }

    let (mcp_altitude, mcp_score) = selected_altitude(mcp_valid, mcp_raw)?;
    let (fms_altitude, fms_score) = selected_altitude(fms_valid, fms_raw)?;
    let (qnh, qnh_score) = pressure_setting(baro_valid, baro_raw)?;
    let mut score = mcp_score + fms_score + qnh_score;

    if reserved_1 != 0 {
        return None;
    }

    if mode_valid {
        score += 4;
    } else if mode_raw == 0 {
        score += 1;
    } else {
        return None;
    }

    if reserved_2 != 0 {
        return None;
    }

    if source_valid {
        score += 3;
    } else if source_raw == 0 {
        score += 1;
    } else {
        return None;
    }

    // small penalty for inconsistent data
    if let (Some(mcp), Some(fms)) = (mcp_altitude, fms_altitude)
        && mcp != fms
    {
        score -= 4;
    }

    for altitude in [mcp_altitude, fms_altitude].into_iter().flatten() {
        // an altitude that is not a multiple of 500
        if (16..=484).contains(&(altitude % 500)) {
            score -= 4;
        }
    }

    let intent = VerticalIntent {
        mcp_altitude,
        fms_altitude,
        qnh,
        modes: mode_valid.then_some(mode_raw),
        source: source_valid.then_some(source_raw),
    };
    Some((intent, score))
}

/// One selected-altitude field: its altitude if the status bit is set, and
/// its score. `None` rejects an unlikely altitude or a raw value without its
/// status bit.
fn selected_altitude(valid: bool, raw: u32) -> Option<(Option<u32>, i32)> {
    if valid && raw != 0 {
        let altitude = raw * 16;
        if (1000..=50000).contains(&altitude) {
            Some((Some(altitude), 13))
        } else {
            // unlikely altitude
            None
        }
    } else if !valid && raw == 0 {
        Some((None, 1))
    } else {
        None
    }
}

/// The barometric pressure setting: `800 + raw * 0.1` in double, narrowed to
/// the `float` C stores it in.
#[expect(
    clippy::suboptimal_flops,
    reason = "C multiplies and adds separately (no FMA contraction); mul_add rounds once and would change the stored float"
)]
fn pressure_setting(valid: bool, raw: u32) -> Option<(Option<f32>, i32)> {
    if valid && raw != 0 {
        let setting = narrow(800.0 + f64::from(raw) * 0.1);
        if (900.0..=1100.0).contains(&setting) {
            Some((Some(setting), 13))
        } else {
            // unlikely pressure setting
            None
        }
    } else if !valid && raw == 0 {
        Some((None, 1))
    } else {
        None
    }
}

/// The `store` half of C's `decodeBDS40`.
fn store_intent(mm: &mut ModesMessage, intent: &VerticalIntent) {
    mm.commb_format = CommBFormat::VerticalIntent;

    if let Some(altitude) = intent.mcp_altitude {
        mm.nav.mcp_altitude_valid = true;
        mm.nav.mcp_altitude = altitude;
    }

    if let Some(altitude) = intent.fms_altitude {
        mm.nav.fms_altitude_valid = true;
        mm.nav.fms_altitude = altitude;
    }

    if let Some(setting) = intent.qnh {
        mm.nav.qnh_valid = true;
        mm.nav.qnh = setting;
    }

    if let Some(mode_raw) = intent.modes {
        mm.nav.modes_valid = true;
        let mut modes = NavModes::default();
        if mode_raw & 4 != 0 {
            modes.insert(NavModes::VNAV);
        }
        if mode_raw & 2 != 0 {
            modes.insert(NavModes::ALT_HOLD);
        }
        if mode_raw & 1 != 0 {
            modes.insert(NavModes::APPROACH);
        }
        mm.nav.modes = modes;
    }

    mm.nav.altitude_source = match intent.source {
        Some(0) => NavAltitudeSource::Unknown,
        Some(1) => NavAltitudeSource::Aircraft,
        Some(2) => NavAltitudeSource::Mcp,
        Some(3) => NavAltitudeSource::Fms,
        Some(_) | None => NavAltitudeSource::Invalid,
    };
}

#[cfg(test)]
mod tests {
    use oxide1090_modes_message::{CommBFormat, ModesMessage, NavAltitudeSource, NavModes};

    use super::decode;
    use crate::field::{Mb, put};
    use crate::store::Store;

    fn message(mb: Mb) -> ModesMessage {
        ModesMessage {
            mb,
            ..ModesMessage::default()
        }
    }

    /// A payload with the given raw altitudes (status bit set when `Some`).
    fn payload(mcp: Option<u32>, fms: Option<u32>) -> Mb {
        let mut mb = [0; 7];
        for (status, first, last, raw) in [(1, 2, 13, mcp), (14, 15, 26, fms)] {
            if let Some(raw) = raw {
                put(&mut mb, status, status, 1);
                put(&mut mb, first, last, raw);
            }
        }
        mb
    }

    #[test]
    fn known_payload_scores_41_and_stores_the_nav_fields() {
        // 85E42F31300000, checked against the C reference: MCP and FMS both
        // 3,008 ft, QNH 1020.0, no modes, no source.
        let mut mm = message([0x85, 0xe4, 0x2f, 0x31, 0x30, 0x00, 0x00]);
        assert_eq!(decode(&mut mm, Store::No), 41);
        assert!(!mm.nav.mcp_altitude_valid);
        assert_eq!(decode(&mut mm, Store::Yes), 41);
        assert_eq!(mm.commb_format, CommBFormat::VerticalIntent);
        assert!(mm.nav.mcp_altitude_valid);
        assert_eq!(mm.nav.mcp_altitude, 3008);
        assert!(mm.nav.fms_altitude_valid);
        assert_eq!(mm.nav.fms_altitude, 3008);
        assert!(mm.nav.qnh_valid);
        assert_eq!(mm.nav.qnh.to_bits(), 1020.0_f32.to_bits());
        assert!(!mm.nav.modes_valid);
        assert_eq!(mm.nav.altitude_source, NavAltitudeSource::Invalid);
    }

    #[test]
    fn no_status_bit_rejects() {
        assert_eq!(decode(&mut message([0; 7]), Store::No), 0);
    }

    #[test]
    fn unlikely_altitude_rejects() {
        // 16 ft, and 52,000 ft.
        assert_eq!(decode(&mut message(payload(Some(1), None)), Store::No), 0);
        assert_eq!(
            decode(&mut message(payload(Some(3250), None)), Store::No),
            0
        );
        // The edges are accepted: 1,000 ft is raw 62.5, so 63 (1,008 ft)...
        assert!(decode(&mut message(payload(Some(63), None)), Store::No) > 0);
        // ... and 50,000 ft is raw 3125.
        assert!(decode(&mut message(payload(Some(3125), None)), Store::No) > 0);
    }

    #[test]
    fn raw_value_without_its_status_bit_rejects() {
        let mut mb = payload(Some(1875), None);
        assert!(decode(&mut message(mb), Store::No) > 0);
        // An FMS altitude whose status bit (14) is clear.
        put(&mut mb, 15, 26, 1875);
        assert_eq!(decode(&mut message(mb), Store::No), 0);
    }

    #[test]
    fn reserved_bits_reject() {
        let mut mb = payload(Some(1875), None);
        assert!(decode(&mut message(mb), Store::No) > 0);
        put(&mut mb, 40, 47, 1);
        assert_eq!(decode(&mut message(mb), Store::No), 0);
        let mut mb = payload(Some(1875), None);
        put(&mut mb, 52, 53, 1);
        assert_eq!(decode(&mut message(mb), Store::No), 0);
    }

    #[test]
    fn scores_add_up_with_penalties() {
        // MCP 30,000 ft only: 13 + 1 (FMS) + 1 (baro) + 1 (mode) + 1 (source).
        assert_eq!(
            decode(&mut message(payload(Some(1875), None)), Store::No),
            17
        );
        // MCP and FMS both valid and equal: 13 + 13 + 1 + 1 + 1.
        assert_eq!(
            decode(&mut message(payload(Some(1875), Some(1875))), Store::No),
            29
        );
        // MCP and FMS differ: -4.
        assert_eq!(
            decode(&mut message(payload(Some(1875), Some(1250))), Store::No),
            25
        );
        // 30,016 ft is not a multiple of 500: -4.
        assert_eq!(
            decode(&mut message(payload(Some(1876), None)), Store::No),
            13
        );
    }

    #[test]
    fn pressure_setting_is_range_checked_and_narrowed_to_float() {
        let mut mb = payload(Some(1875), None);
        put(&mut mb, 27, 27, 1);
        put(&mut mb, 28, 39, 2132);
        let mut mm = message(mb);
        assert_eq!(decode(&mut mm, Store::Yes), 17 + 12);
        assert_eq!(mm.nav.qnh.to_bits(), 1013.2_f32.to_bits());
        // 800 + 0.1 * 1 = 800.1 millibars is out of range.
        put(&mut mb, 28, 39, 1);
        assert_eq!(decode(&mut message(mb), Store::No), 0);
    }

    #[test]
    fn modes_and_source_are_stored() {
        let mut mb = payload(Some(1875), None);
        put(&mut mb, 48, 48, 1);
        put(&mut mb, 49, 51, 0b101);
        put(&mut mb, 54, 54, 1);
        put(&mut mb, 55, 56, 2);
        let mut mm = message(mb);
        assert_eq!(decode(&mut mm, Store::Yes), 13 + 1 + 1 + 4 + 3);
        assert!(mm.nav.modes_valid);
        assert!(mm.nav.modes.contains(NavModes::VNAV));
        assert!(mm.nav.modes.contains(NavModes::APPROACH));
        assert!(!mm.nav.modes.contains(NavModes::ALT_HOLD));
        assert_eq!(mm.nav.altitude_source, NavAltitudeSource::Mcp);
    }

    #[test]
    fn source_values_map_to_the_nav_sources() {
        for (raw, expected) in [
            (0, NavAltitudeSource::Unknown),
            (1, NavAltitudeSource::Aircraft),
            (2, NavAltitudeSource::Mcp),
            (3, NavAltitudeSource::Fms),
        ] {
            let mut mb = payload(Some(1875), None);
            put(&mut mb, 54, 54, 1);
            put(&mut mb, 55, 56, raw);
            let mut mm = message(mb);
            assert!(decode(&mut mm, Store::Yes) > 0);
            assert_eq!(mm.nav.altitude_source, expected, "raw {raw}");
        }
    }

    #[test]
    fn mode_bits_without_the_status_bit_reject() {
        let mut mb = payload(Some(1875), None);
        put(&mut mb, 49, 51, 1);
        assert_eq!(decode(&mut message(mb), Store::No), 0);
    }
}
