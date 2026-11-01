// Copyright (C) 2026 Fred Clausen
// SPDX-License-Identifier: GPL-3.0-or-later
//
// Derived from readsb's mode_s.c (`decodeESTargetStatus`), which carries:
//
// Part of readsb, a Mode-S/ADSB/TIS message decoder.
//
// mode_s.c: Mode S message decoding.
//
// Copyright (c) 2019 Michael Wolf <michael@mictronics.de>
//
// This code is based on a detached fork of dump1090-fa.
//
// Copyright (c) 2014-2016 Oliver Jowett <oliver@mutability.co.uk>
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
//
// This file incorporates work covered by the following copyright and
// license:
//
// Copyright (C) 2012 by Salvatore Sanfilippo <antirez@gmail.com>
//
// All rights reserved. (BSD-style terms, as in mode_s.c.)

//! Target state and status (type code 29), in its version 1 and version 2
//! forms.

use oxide1090_modes_message::{HeadingType, ModesMessage, NavAltitudeSource, NavModes, SilType};

use super::convert::{emergency_from_bits, float_from, int_from, narrow, unsigned_from};
use super::imf::{ImfCheck, set_imf};
use super::me::{Me, bits, flag};

/// `decodeESTargetStatus`: subtype 0 (version 1) and subtype 1 (version 2).
pub(super) fn decode_target_status(mm: &mut ModesMessage, me: Me, check_imf: ImfCheck) {
    mm.mesub = bits::<6, 7>(me); // an unusual message: only 2 bits of subtype

    if check_imf == ImfCheck::Check && flag::<51>(me) {
        set_imf(mm);
    }

    if mm.mesub == 0 && !flag::<11>(me) {
        // Target state and status, V1
        decode_target_status_v1(mm, me);
    } else if mm.mesub == 1 {
        // Target state and status, V2
        decode_target_status_v2(mm, me);
    }
}

/// Target state and status, version 1.
fn decode_target_status_v1(mm: &mut ModesMessage, me: Me) {
    // 8-9: vertical source
    match bits::<8, 9>(me) {
        1 => mm.nav.altitude_source = NavAltitudeSource::Mcp,
        2 => mm.nav.altitude_source = NavAltitudeSource::Aircraft,
        3 => mm.nav.altitude_source = NavAltitudeSource::Fms,
        _ => {} // nothing
    }
    // 10: target altitude type (MSL or Baro, ignored)
    // 11: backward compatibility bit, always 0
    // 12-13: target alt capabilities (ignored)
    // 14-15: vertical mode
    match bits::<14, 15>(me) {
        1 => {
            // "acquiring"
            mm.nav.modes_valid = true;
            if mm.nav.altitude_source == NavAltitudeSource::Fms {
                mm.nav.modes.insert(NavModes::VNAV);
            } else {
                mm.nav.modes.insert(NavModes::AUTOPILOT);
            }
        }
        2 => {
            // "maintaining"
            mm.nav.modes_valid = true;
            if mm.nav.altitude_source == NavAltitudeSource::Fms {
                mm.nav.modes.insert(NavModes::VNAV);
            } else if mm.nav.altitude_source == NavAltitudeSource::Aircraft {
                mm.nav.modes.insert(NavModes::ALT_HOLD);
            } else {
                mm.nav.modes.insert(NavModes::AUTOPILOT);
            }
        }
        _ => {} // nothing
    }

    // 16-25: target altitude
    let alt = -1000 + 100 * int_from(bits::<16, 25>(me));
    match mm.nav.altitude_source {
        NavAltitudeSource::Mcp => {
            mm.nav.mcp_altitude_valid = true;
            mm.nav.mcp_altitude = unsigned_from(alt);
        }
        NavAltitudeSource::Fms => {
            mm.nav.fms_altitude_valid = true;
            mm.nav.fms_altitude = unsigned_from(alt);
        }
        _ => {} // nothing
    }
    // 26-27: horizontal data source
    let h_source = bits::<26, 27>(me);
    if h_source != 0 {
        // 28-36: target heading/track
        mm.nav.heading_valid = true;
        mm.nav.heading = float_from(bits::<28, 36>(me));
        // 37: track vs heading
        if flag::<37>(me) {
            mm.nav.heading_type = HeadingType::GroundTrack;
        } else {
            mm.nav.heading_type = HeadingType::MagneticOrTrue;
        }
    }
    // 38-39: horizontal mode
    match bits::<38, 39>(me) {
        1 | 2 => {
            // acquiring, maintaining
            mm.nav.modes_valid = true;
            if h_source == 3 {
                // FMS
                mm.nav.modes.insert(NavModes::LNAV);
            } else {
                mm.nav.modes.insert(NavModes::AUTOPILOT);
            }
        }
        _ => {} // nothing
    }

    // 40-43: NACp
    mm.accuracy.nac_p_valid = true;
    mm.accuracy.nac_p = bits::<40, 43>(me);

    // 44:    NICbaro
    mm.accuracy.nic_baro_valid = true;
    mm.accuracy.nic_baro = flag::<44>(me);

    // 45-46: SIL
    mm.accuracy.sil = bits::<45, 46>(me);
    mm.accuracy.sil_type = SilType::Unknown;

    // 47-51: reserved

    // 52-53: TCAS status
    match bits::<52, 53>(me) {
        1 => {
            mm.nav.modes_valid = true;
            // no tcas
        }
        2 | 3 => {
            mm.nav.modes_valid = true;
            mm.nav.modes.insert(NavModes::TCAS);
        }
        0 => {
            // assume TCAS if we had any other modes
            // but don't enable modes just for this
            mm.nav.modes.insert(NavModes::TCAS);
        }
        _ => {} // nothing
    }

    // 54-56: emergency/priority
    mm.emergency_valid = true;
    mm.emergency = emergency_from_bits(bits::<54, 56>(me));
}

/// Target state and status, version 2.
#[expect(
    clippy::suboptimal_flops,
    reason = "mul_add would fuse the multiply and add into one rounding; C (-std=c11, no contraction) rounds twice, and the result must match it bit for bit"
)]
fn decode_target_status_v2(mm: &mut ModesMessage, me: Me) {
    // 8: SIL
    let is_fms = flag::<9>(me);

    let alt_bits = bits::<10, 20>(me);
    if alt_bits != 0 {
        if is_fms {
            mm.nav.fms_altitude_valid = true;
            mm.nav.fms_altitude = (alt_bits - 1) * 32;
        } else {
            mm.nav.mcp_altitude_valid = true;
            mm.nav.mcp_altitude = (alt_bits - 1) * 32;
        }
    }

    let baro_bits = bits::<21, 29>(me);
    if baro_bits != 0 {
        mm.nav.qnh_valid = true;
        mm.nav.qnh = narrow(800.0 + f64::from(baro_bits - 1) * 0.8);
    }

    if flag::<30>(me) {
        mm.nav.heading_valid = true;
        // two's complement -180..+180, which is conveniently
        // also the same as unsigned 0..360
        mm.nav.heading = narrow(f64::from(bits::<31, 39>(me)) * 180.0 / 256.0);
        mm.nav.heading_type = HeadingType::MagneticOrTrue;
    }

    // 40-43: NACp
    mm.accuracy.nac_p_valid = true;
    mm.accuracy.nac_p = bits::<40, 43>(me);

    // 44:    NICbaro
    mm.accuracy.nic_baro_valid = true;
    mm.accuracy.nic_baro = flag::<44>(me);

    // 45-46: SIL
    mm.accuracy.sil = bits::<45, 46>(me);
    mm.accuracy.sil_type = SilType::Unknown;

    // 47: mode bits validity
    if flag::<47>(me) {
        // 48-54: mode bits
        mm.nav.modes_valid = true;
        let mut modes = NavModes::default();
        if flag::<48>(me) {
            modes.insert(NavModes::AUTOPILOT);
        }
        if flag::<49>(me) {
            modes.insert(NavModes::VNAV);
        }
        if flag::<50>(me) {
            modes.insert(NavModes::ALT_HOLD);
        }
        // 51: IMF
        if flag::<52>(me) {
            modes.insert(NavModes::APPROACH);
        }
        if flag::<53>(me) {
            modes.insert(NavModes::TCAS);
        }
        if flag::<54>(me) {
            modes.insert(NavModes::LNAV);
        }
        mm.nav.modes = modes;
    }

    // 55-56 reserved
}

#[cfg(test)]
mod tests {
    use oxide1090_modes_message::{
        AddrType, Emergency, HeadingType, ModesMessage, NavAltitudeSource, NavModes, SilType,
    };

    use super::decode_target_status;
    use crate::es::imf::ImfCheck;
    use crate::es::me::build;

    fn decode(fields: &[(u32, u32, u64)], check_imf: ImfCheck) -> ModesMessage {
        let mut mm = ModesMessage {
            metype: 29,
            addr: 0x00ab_ebe0,
            addrtype: AddrType::TisbIcao,
            ..ModesMessage::default()
        };
        let mut all = vec![(1, 5, 29)];
        all.extend_from_slice(fields);
        decode_target_status(&mut mm, build(&all), check_imf);
        mm
    }

    fn modes(list: &[NavModes]) -> NavModes {
        let mut modes = NavModes::default();
        for &mode in list {
            modes.insert(mode);
        }
        modes
    }

    #[test]
    fn version_1_decodes_every_field() {
        let mm = decode(
            &[
                (6, 7, 0),
                (8, 9, 1),     // MCP
                (14, 15, 1),   // acquiring
                (16, 25, 300), // 29000 ft
                (26, 27, 1),
                (28, 36, 270),
                (37, 37, 1), // track
                (38, 39, 2),
                (40, 43, 9),
                (44, 44, 1),
                (45, 46, 2),
                (52, 53, 3),
                (54, 56, 4),
            ],
            ImfCheck::Skip,
        );
        assert_eq!(mm.mesub, 0);
        assert_eq!(mm.nav.altitude_source, NavAltitudeSource::Mcp);
        assert!(mm.nav.modes_valid);
        assert_eq!(mm.nav.modes, modes(&[NavModes::AUTOPILOT, NavModes::TCAS]));
        assert!(mm.nav.mcp_altitude_valid);
        assert_eq!(mm.nav.mcp_altitude, 29000);
        assert!(!mm.nav.fms_altitude_valid);
        assert!(mm.nav.heading_valid);
        assert_eq!(mm.nav.heading, 270.0);
        assert_eq!(mm.nav.heading_type, HeadingType::GroundTrack);
        assert!(mm.accuracy.nac_p_valid);
        assert_eq!(mm.accuracy.nac_p, 9);
        assert!(mm.accuracy.nic_baro_valid && mm.accuracy.nic_baro);
        assert_eq!(mm.accuracy.sil, 2);
        assert_eq!(mm.accuracy.sil_type, SilType::Unknown);
        assert!(mm.emergency_valid);
        assert_eq!(mm.emergency, Emergency::Nordo);
        assert_eq!(mm.addr, 0x00ab_ebe0);
    }

    #[test]
    fn version_1_is_skipped_when_the_compatibility_bit_is_set() {
        let mm = decode(
            &[(6, 7, 0), (11, 11, 1), (8, 9, 1), (14, 15, 1)],
            ImfCheck::Skip,
        );
        assert_eq!(mm.mesub, 0);
        let expected = ModesMessage {
            metype: 29,
            mesub: 0,
            addr: 0x00ab_ebe0,
            addrtype: AddrType::TisbIcao,
            ..ModesMessage::default()
        };
        assert_eq!(mm, expected);
    }

    #[test]
    fn version_1_vertical_modes_depend_on_the_altitude_source() {
        // (source, vertical mode) -> modes
        for (source, vmode, expected) in [
            (3, 1, Some(NavModes::VNAV)),
            (3, 2, Some(NavModes::VNAV)),
            (2, 1, Some(NavModes::AUTOPILOT)),
            (2, 2, Some(NavModes::ALT_HOLD)),
            (1, 1, Some(NavModes::AUTOPILOT)),
            (1, 2, Some(NavModes::AUTOPILOT)),
            (0, 2, Some(NavModes::AUTOPILOT)),
            (1, 0, None),
            (1, 3, None),
        ] {
            let mm = decode(
                &[(8, 9, source), (14, 15, vmode), (52, 53, 1)],
                ImfCheck::Skip,
            );
            // TCAS status 1 sets modes_valid and no mode of its own.
            assert!(mm.nav.modes_valid);
            assert_eq!(
                mm.nav.modes,
                expected.map_or_else(NavModes::default, |mode| modes(&[mode])),
                "source {source} vmode {vmode}"
            );
        }
    }

    #[test]
    fn version_1_altitude_sources_choose_where_the_altitude_goes() {
        let fms = decode(&[(8, 9, 3), (16, 25, 1000)], ImfCheck::Skip);
        assert_eq!(fms.nav.altitude_source, NavAltitudeSource::Fms);
        assert!(fms.nav.fms_altitude_valid && !fms.nav.mcp_altitude_valid);
        assert_eq!(fms.nav.fms_altitude, 99000);

        for source in [0, 2] {
            let mm = decode(&[(8, 9, source), (16, 25, 1000)], ImfCheck::Skip);
            assert!(!mm.nav.fms_altitude_valid && !mm.nav.mcp_altitude_valid);
        }
        assert_eq!(
            decode(&[(8, 9, 2)], ImfCheck::Skip).nav.altitude_source,
            NavAltitudeSource::Aircraft
        );
        assert_eq!(
            decode(&[(8, 9, 0)], ImfCheck::Skip).nav.altitude_source,
            NavAltitudeSource::Invalid
        );
    }

    #[test]
    fn version_1_altitude_below_zero_wraps_to_unsigned_as_in_c() {
        let mm = decode(&[(8, 9, 1), (16, 25, 5)], ImfCheck::Skip);
        assert_eq!(mm.nav.mcp_altitude, 4_294_966_796);
        assert_eq!(mm.nav.mcp_altitude, (-500_i32).cast_unsigned());
    }

    #[test]
    fn version_1_horizontal_modes_and_headings() {
        // FMS horizontal source: LNAV.
        let mm = decode(
            &[(26, 27, 3), (28, 36, 5), (38, 39, 1), (52, 53, 1)],
            ImfCheck::Skip,
        );
        assert_eq!(mm.nav.modes, NavModes::LNAV);
        assert_eq!(mm.nav.heading, 5.0);
        assert_eq!(mm.nav.heading_type, HeadingType::MagneticOrTrue);

        // Another source with horizontal mode "maintaining": autopilot.
        let mm = decode(&[(26, 27, 2), (38, 39, 2), (52, 53, 1)], ImfCheck::Skip);
        assert_eq!(mm.nav.modes, NavModes::AUTOPILOT);

        // No source: no heading, and modes 0 and 3 add nothing.
        for hmode in [0, 3] {
            let mm = decode(&[(38, 39, hmode), (52, 53, 1)], ImfCheck::Skip);
            assert!(!mm.nav.heading_valid);
            assert_eq!(mm.nav.modes, NavModes::default());
        }
    }

    #[test]
    fn version_1_tcas_status() {
        // 0: TCAS flagged, but no modes are enabled for it.
        let mm = decode(&[(52, 53, 0)], ImfCheck::Skip);
        assert!(!mm.nav.modes_valid);
        assert_eq!(mm.nav.modes, NavModes::TCAS);
        // 1: valid, no TCAS.
        let mm = decode(&[(52, 53, 1)], ImfCheck::Skip);
        assert!(mm.nav.modes_valid);
        assert_eq!(mm.nav.modes, NavModes::default());
        // 2 and 3: TCAS.
        for status in [2, 3] {
            let mm = decode(&[(52, 53, status)], ImfCheck::Skip);
            assert!(mm.nav.modes_valid);
            assert_eq!(mm.nav.modes, NavModes::TCAS);
        }
    }

    #[test]
    fn version_2_decodes_every_field() {
        let mm = decode(
            &[
                (6, 7, 1),
                (9, 9, 0),
                (10, 20, 1001), // (1001 - 1) * 32
                (21, 29, 300),
                (30, 30, 1),
                (31, 39, 128),
                (40, 43, 10),
                (44, 44, 0),
                (45, 46, 3),
                (47, 47, 1),
                (48, 54, 0b101_0110), // AP, ALT_HOLD, approach, TCAS
            ],
            ImfCheck::Skip,
        );
        assert_eq!(mm.mesub, 1);
        assert!(mm.nav.mcp_altitude_valid);
        assert_eq!(mm.nav.mcp_altitude, 32000);
        assert!(!mm.nav.fms_altitude_valid);
        assert!(mm.nav.qnh_valid);
        assert_eq!(mm.nav.qnh, 1039.2);
        assert!(mm.nav.heading_valid);
        assert_eq!(mm.nav.heading, 90.0);
        assert_eq!(mm.nav.heading_type, HeadingType::MagneticOrTrue);
        assert_eq!(mm.accuracy.nac_p, 10);
        assert!(mm.accuracy.nic_baro_valid && !mm.accuracy.nic_baro);
        assert_eq!(mm.accuracy.sil, 3);
        assert_eq!(mm.accuracy.sil_type, SilType::Unknown);
        assert!(mm.nav.modes_valid);
        assert_eq!(
            mm.nav.modes,
            modes(&[
                NavModes::AUTOPILOT,
                NavModes::ALT_HOLD,
                NavModes::APPROACH,
                NavModes::TCAS,
            ])
        );
        // The version 2 form sets no emergency and no altitude source.
        assert!(!mm.emergency_valid);
        assert_eq!(mm.nav.altitude_source, NavAltitudeSource::Invalid);
    }

    #[test]
    fn version_2_every_mode_bit_has_its_own_mode() {
        for (bit, mode) in [
            (48, NavModes::AUTOPILOT),
            (49, NavModes::VNAV),
            (50, NavModes::ALT_HOLD),
            (52, NavModes::APPROACH),
            (53, NavModes::TCAS),
            (54, NavModes::LNAV),
        ] {
            let mm = decode(&[(6, 7, 1), (47, 47, 1), (bit, bit, 1)], ImfCheck::Skip);
            assert!(mm.nav.modes_valid);
            assert_eq!(mm.nav.modes, mode, "bit {bit}");
        }
        // Bit 51 is the IMF, not a mode; without bit 47 the modes are not valid.
        let mm = decode(&[(6, 7, 1), (47, 47, 1), (51, 51, 1)], ImfCheck::Skip);
        assert!(mm.nav.modes_valid);
        assert_eq!(mm.nav.modes, NavModes::default());
        let mm = decode(&[(6, 7, 1), (48, 54, 0x7f)], ImfCheck::Skip);
        assert!(!mm.nav.modes_valid);
        assert_eq!(mm.nav.modes, NavModes::default());
    }

    #[test]
    fn version_2_selected_altitude_source_and_zero_fields() {
        let fms = decode(&[(6, 7, 1), (9, 9, 1), (10, 20, 2)], ImfCheck::Skip);
        assert!(fms.nav.fms_altitude_valid && !fms.nav.mcp_altitude_valid);
        assert_eq!(fms.nav.fms_altitude, 32);
        // A zero altitude, pressure, and cleared heading flag are all "no data".
        let none = decode(&[(6, 7, 1)], ImfCheck::Skip);
        assert!(!none.nav.fms_altitude_valid && !none.nav.mcp_altitude_valid);
        assert!(!none.nav.qnh_valid);
        assert!(!none.nav.heading_valid);
        assert!(none.accuracy.nac_p_valid);
        // A pressure code of 1 is exactly 800.
        assert_eq!(
            decode(&[(6, 7, 1), (21, 29, 1)], ImfCheck::Skip).nav.qnh,
            800.0
        );
    }

    #[test]
    fn subtypes_two_and_three_decode_nothing_but_the_subtype() {
        for sub in [2, 3] {
            let mm = decode(
                &[(6, 7, sub), (8, 9, 1), (14, 15, 1), (40, 43, 15)],
                ImfCheck::Skip,
            );
            assert_eq!(u64::from(mm.mesub), sub);
            assert!(!mm.accuracy.nac_p_valid && !mm.nav.modes_valid);
        }
    }

    #[test]
    fn bit_51_is_the_imf_when_asked_for_every_subtype() {
        for sub in 0..4 {
            let fields = [(6, 7, sub), (51, 51, 1)];
            assert_eq!(decode(&fields, ImfCheck::Skip).addr, 0x00ab_ebe0);
            let mm = decode(&fields, ImfCheck::Check);
            assert_eq!(mm.addr, 0x01ab_ebe0, "subtype {sub}");
            assert_eq!(mm.addrtype, AddrType::TisbTrackfile);
        }
    }
}
