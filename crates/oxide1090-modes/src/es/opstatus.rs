// Copyright (C) 2026 Fred Clausen
// SPDX-License-Identifier: GPL-3.0-or-later
//
// Derived from readsb's mode_s.c (`decodeESOperationalStatus`), which carries:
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

//! Aircraft operational status (type code 31, subtypes 0 and 1, ADS-B
//! versions 0 to 2).

use oxide1090_modes_message::{HeadingType, ModesMessage, SilType};

use super::convert::bitfield_byte;
use super::imf::{ImfCheck, set_imf};
use super::me::{Me, bits, flag};

/// `decodeESOperationalStatus`: subtype 0 is airborne, 1 is surface; the
/// layout of the rest depends on the ADS-B version in bits 41 to 43.
pub(super) fn decode_operational_status(mm: &mut ModesMessage, me: Me, check_imf: ImfCheck) {
    mm.mesub = bits::<6, 8>(me);

    // Aircraft Operational Status
    if check_imf == ImfCheck::Check && flag::<56>(me) {
        set_imf(mm);
    }

    if mm.mesub == 0 || mm.mesub == 1 {
        mm.opstatus.valid = true;
        mm.opstatus.version = bitfield_byte(bits::<41, 43>(me));

        match mm.opstatus.version {
            0 => decode_version_0(mm, me),
            1 => decode_version_1(mm, me),
            2 => decode_version_2(mm, me),
            _ => {}
        }
    }
}

/// ADS-B version 0.
fn decode_version_0(mm: &mut ModesMessage, me: Me) {
    if mm.mesub == 0 && bits::<9, 10>(me) == 0 {
        mm.opstatus.cc_acas = !flag::<12>(me);
        mm.opstatus.cc_cdti = flag::<13>(me);
    }
}

/// ADS-B version 1.
fn decode_version_1(mm: &mut ModesMessage, me: Me) {
    if bits::<25, 26>(me) == 0 {
        mm.opstatus.om_acas_ra = flag::<27>(me);
        mm.opstatus.om_ident = flag::<28>(me);
        mm.opstatus.om_atc = flag::<29>(me);
    }

    if mm.mesub == 0 && bits::<9, 10>(me) == 0 && bits::<13, 14>(me) == 0 {
        // airborne
        mm.opstatus.cc_acas = !flag::<11>(me);
        mm.opstatus.cc_cdti = flag::<12>(me);
        mm.opstatus.cc_arv = flag::<15>(me);
        mm.opstatus.cc_ts = flag::<16>(me);
        mm.opstatus.cc_tc = bitfield_byte(bits::<17, 18>(me));
    } else if mm.mesub == 1 && bits::<9, 10>(me) == 0 && bits::<13, 14>(me) == 0 {
        // surface
        mm.opstatus.cc_poa = flag::<11>(me);
        mm.opstatus.cc_cdti = flag::<12>(me);
        mm.opstatus.cc_b2_low = flag::<15>(me);
        mm.opstatus.cc_lw_valid = true;
        mm.opstatus.cc_lw = bits::<21, 24>(me);
    }

    mm.accuracy.nic_a_valid = true;
    mm.accuracy.nic_a = flag::<44>(me);
    mm.accuracy.nac_p_valid = true;
    mm.accuracy.nac_p = bits::<45, 48>(me);
    mm.accuracy.sil_type = SilType::Unknown;
    mm.accuracy.sil = bits::<51, 52>(me);

    mm.opstatus.hrd = heading_reference(me);

    if mm.mesub == 0 {
        mm.accuracy.nic_baro_valid = true;
        mm.accuracy.nic_baro = flag::<53>(me);
    } else {
        set_track_angle_heading(mm, me);
    }
}

/// ADS-B version 2.
fn decode_version_2(mm: &mut ModesMessage, me: Me) {
    if bits::<25, 26>(me) == 0 {
        mm.opstatus.om_acas_ra = flag::<27>(me);
        mm.opstatus.om_ident = flag::<28>(me);
        mm.opstatus.om_atc = flag::<29>(me);
        mm.opstatus.om_saf = flag::<30>(me);
        mm.accuracy.sda_valid = true;
        mm.accuracy.sda = bits::<31, 32>(me);
    }

    if mm.mesub == 0 && bits::<9, 10>(me) == 0 {
        // airborne
        mm.opstatus.cc_acas = flag::<11>(me); // nb inverted sense versus v0/v1
        mm.opstatus.cc_1090_in = flag::<12>(me);
        mm.opstatus.cc_arv = flag::<15>(me);
        mm.opstatus.cc_ts = flag::<16>(me);
        mm.opstatus.cc_tc = bitfield_byte(bits::<17, 18>(me));
        mm.opstatus.cc_uat_in = flag::<19>(me);
    } else if mm.mesub == 1 && bits::<9, 10>(me) == 0 {
        // surface
        mm.opstatus.cc_poa = flag::<11>(me);
        mm.opstatus.cc_1090_in = flag::<12>(me);
        mm.opstatus.cc_b2_low = flag::<15>(me);
        mm.opstatus.cc_uat_in = flag::<16>(me);
        mm.accuracy.nac_v_valid = true;
        mm.accuracy.nac_v = bits::<17, 19>(me);
        mm.accuracy.nic_c_valid = true;
        mm.accuracy.nic_c = flag::<20>(me);
        mm.opstatus.cc_lw_valid = true;
        mm.opstatus.cc_lw = bits::<21, 24>(me);
        mm.opstatus.cc_antenna_offset = bits::<33, 40>(me);
    }

    mm.accuracy.nic_a_valid = true;
    mm.accuracy.nic_a = flag::<44>(me);
    mm.accuracy.nac_p_valid = true;
    mm.accuracy.nac_p = bits::<45, 48>(me);
    mm.accuracy.sil = bits::<51, 52>(me);
    mm.accuracy.sil_type = if flag::<55>(me) {
        SilType::PerSample
    } else {
        SilType::PerHour
    };
    mm.opstatus.hrd = heading_reference(me);
    if mm.mesub == 0 {
        mm.accuracy.gva_valid = true;
        mm.accuracy.gva = bits::<49, 50>(me);
        mm.accuracy.nic_baro_valid = true;
        mm.accuracy.nic_baro = flag::<53>(me);
    } else {
        set_track_angle_heading(mm, me);
    }
}

/// Bit 54: the horizontal reference direction.
fn heading_reference(me: Me) -> HeadingType {
    if flag::<54>(me) {
        HeadingType::Magnetic
    } else {
        HeadingType::True
    }
}

/// Bit 53 of a surface message: what surface movement reports.
///
/// See DO-260B 2.2.3.2.7.2.12: TAH=0 means surface movement reports ground
/// track, TAH=1 that it reports aircraft heading.
fn set_track_angle_heading(mm: &mut ModesMessage, me: Me) {
    mm.opstatus.tah = if flag::<53>(me) {
        mm.opstatus.hrd
    } else {
        HeadingType::GroundTrack
    };
}

#[cfg(test)]
mod tests {
    use oxide1090_modes_message::{AddrType, HeadingType, ModesMessage, SilType};

    use super::decode_operational_status;
    use crate::es::imf::ImfCheck;
    use crate::es::me::build;

    fn decode(fields: &[(u32, u32, u64)], check_imf: ImfCheck) -> ModesMessage {
        let mut mm = ModesMessage {
            metype: 31,
            addr: 0x00ab_bd47,
            addrtype: AddrType::AdsrIcao,
            ..ModesMessage::default()
        };
        let mut all = vec![(1, 5, 31)];
        all.extend_from_slice(fields);
        decode_operational_status(&mut mm, build(&all), check_imf);
        mm
    }

    /// The subtype and ADS-B version fields.
    fn head(sub: u64, version: u64) -> [(u32, u32, u64); 2] {
        [(6, 8, sub), (41, 43, version)]
    }

    fn with(head: [(u32, u32, u64); 2], rest: &[(u32, u32, u64)]) -> Vec<(u32, u32, u64)> {
        let mut fields = head.to_vec();
        fields.extend_from_slice(rest);
        fields
    }

    #[test]
    fn other_subtypes_set_only_the_subtype() {
        for sub in 2..8 {
            let mm = decode(
                &with(head(sub, 2), &[(11, 11, 1), (44, 44, 1)]),
                ImfCheck::Skip,
            );
            assert_eq!(u64::from(mm.mesub), sub);
            assert!(!mm.opstatus.valid);
            assert_eq!(mm.opstatus.version, 0);
            assert!(!mm.accuracy.nic_a_valid);
        }
    }

    #[test]
    fn an_unknown_version_is_valid_but_decodes_nothing_more() {
        for version in 3..8 {
            let mm = decode(
                &with(head(0, version), &[(11, 11, 1), (44, 44, 1)]),
                ImfCheck::Skip,
            );
            assert!(mm.opstatus.valid);
            assert_eq!(u64::from(mm.opstatus.version), version);
            assert!(!mm.accuracy.nic_a_valid);
            assert!(!mm.opstatus.cc_acas);
        }
    }

    #[test]
    fn version_0_airborne_capability() {
        let mm = decode(
            &with(head(0, 0), &[(12, 12, 0), (13, 13, 1)]),
            ImfCheck::Skip,
        );
        assert!(mm.opstatus.valid);
        assert_eq!(mm.opstatus.version, 0);
        // The ACAS bit has inverted sense.
        assert!(mm.opstatus.cc_acas);
        assert!(mm.opstatus.cc_cdti);

        let mm = decode(
            &with(head(0, 0), &[(12, 12, 1), (13, 13, 0)]),
            ImfCheck::Skip,
        );
        assert!(!mm.opstatus.cc_acas);
        assert!(!mm.opstatus.cc_cdti);
    }

    #[test]
    fn version_0_needs_an_airborne_message_with_zero_reserved_bits() {
        for fields in [
            with(head(1, 0), &[(12, 12, 0), (13, 13, 1)]),
            with(head(0, 0), &[(9, 10, 1), (12, 12, 0), (13, 13, 1)]),
        ] {
            let mm = decode(&fields, ImfCheck::Skip);
            assert!(mm.opstatus.valid);
            assert!(!mm.opstatus.cc_acas && !mm.opstatus.cc_cdti);
        }
    }

    #[test]
    fn version_1_airborne() {
        let mm = decode(
            &with(
                head(0, 1),
                &[
                    (11, 11, 0),
                    (12, 12, 1),
                    (15, 15, 1),
                    (16, 16, 1),
                    (17, 18, 2),
                    (25, 26, 0),
                    (27, 27, 1),
                    (28, 28, 1),
                    (29, 29, 0),
                    (44, 44, 1),
                    (45, 48, 11),
                    (51, 52, 3),
                    (53, 53, 1),
                    (54, 54, 1),
                ],
            ),
            ImfCheck::Skip,
        );
        assert!(mm.opstatus.valid);
        assert_eq!(mm.opstatus.version, 1);
        assert!(mm.opstatus.om_acas_ra && mm.opstatus.om_ident && !mm.opstatus.om_atc);
        assert!(mm.opstatus.cc_acas);
        assert!(mm.opstatus.cc_cdti && mm.opstatus.cc_arv && mm.opstatus.cc_ts);
        assert_eq!(mm.opstatus.cc_tc, 2);
        assert!(mm.accuracy.nic_a_valid && mm.accuracy.nic_a);
        assert!(mm.accuracy.nac_p_valid);
        assert_eq!(mm.accuracy.nac_p, 11);
        assert_eq!(mm.accuracy.sil, 3);
        assert_eq!(mm.accuracy.sil_type, SilType::Unknown);
        assert_eq!(mm.opstatus.hrd, HeadingType::Magnetic);
        assert!(mm.accuracy.nic_baro_valid && mm.accuracy.nic_baro);
        // Airborne messages have no surface fields.
        assert_eq!(mm.opstatus.tah, HeadingType::Invalid);
        assert!(!mm.opstatus.cc_lw_valid);
    }

    #[test]
    fn version_1_surface() {
        let mm = decode(
            &with(
                head(1, 1),
                &[
                    (11, 11, 1),
                    (12, 12, 1),
                    (15, 15, 1),
                    (21, 24, 6),
                    (25, 26, 1), // reserved bits set: no operational mode
                    (27, 29, 7),
                    (53, 53, 1),
                    (54, 54, 0),
                ],
            ),
            ImfCheck::Skip,
        );
        assert!(mm.opstatus.cc_poa && mm.opstatus.cc_cdti && mm.opstatus.cc_b2_low);
        assert!(mm.opstatus.cc_lw_valid);
        assert_eq!(mm.opstatus.cc_lw, 6);
        assert!(!mm.opstatus.om_acas_ra && !mm.opstatus.om_ident && !mm.opstatus.om_atc);
        assert_eq!(mm.opstatus.hrd, HeadingType::True);
        // TAH=1: movement reports the heading, which is the reference direction.
        assert_eq!(mm.opstatus.tah, HeadingType::True);
        assert!(!mm.accuracy.nic_baro_valid);

        let mm = decode(
            &with(head(1, 1), &[(53, 53, 0), (54, 54, 1)]),
            ImfCheck::Skip,
        );
        assert_eq!(mm.opstatus.hrd, HeadingType::Magnetic);
        assert_eq!(mm.opstatus.tah, HeadingType::GroundTrack);
        let mm = decode(
            &with(head(1, 1), &[(53, 53, 1), (54, 54, 1)]),
            ImfCheck::Skip,
        );
        assert_eq!(mm.opstatus.tah, HeadingType::Magnetic);
    }

    #[test]
    fn version_1_capability_needs_zero_reserved_bits() {
        for reserved in [(9, 10, 1), (13, 14, 2)] {
            for sub in [0, 1] {
                let mm = decode(
                    &with(head(sub, 1), &[reserved, (12, 12, 1), (15, 15, 1)]),
                    ImfCheck::Skip,
                );
                assert!(!mm.opstatus.cc_cdti && !mm.opstatus.cc_arv && !mm.opstatus.cc_b2_low);
                assert!(!mm.opstatus.cc_lw_valid);
                // The accuracy fields do not depend on them.
                assert!(mm.accuracy.nic_a_valid);
            }
        }
    }

    #[test]
    fn version_2_airborne() {
        let mm = decode(
            &with(
                head(0, 2),
                &[
                    (11, 11, 1),
                    (12, 12, 1),
                    (15, 15, 0),
                    (16, 16, 1),
                    (17, 18, 1),
                    (19, 19, 1),
                    (25, 26, 0),
                    (27, 30, 0b1011),
                    (31, 32, 2),
                    (44, 44, 0),
                    (45, 48, 10),
                    (49, 50, 2),
                    (51, 52, 3),
                    (53, 53, 1),
                    (54, 54, 0),
                    (55, 55, 1),
                ],
            ),
            ImfCheck::Skip,
        );
        assert_eq!(mm.opstatus.version, 2);
        assert!(mm.opstatus.om_acas_ra && !mm.opstatus.om_ident);
        assert!(mm.opstatus.om_atc && mm.opstatus.om_saf);
        assert!(mm.accuracy.sda_valid);
        assert_eq!(mm.accuracy.sda, 2);
        // The ACAS bit has the opposite sense of version 0 and 1.
        assert!(mm.opstatus.cc_acas);
        assert!(mm.opstatus.cc_1090_in && mm.opstatus.cc_ts && mm.opstatus.cc_uat_in);
        assert!(!mm.opstatus.cc_arv);
        assert_eq!(mm.opstatus.cc_tc, 1);
        assert!(mm.accuracy.nic_a_valid && !mm.accuracy.nic_a);
        assert_eq!(mm.accuracy.nac_p, 10);
        assert_eq!(mm.accuracy.sil, 3);
        assert_eq!(mm.accuracy.sil_type, SilType::PerSample);
        assert_eq!(mm.opstatus.hrd, HeadingType::True);
        assert!(mm.accuracy.gva_valid);
        assert_eq!(mm.accuracy.gva, 2);
        assert!(mm.accuracy.nic_baro_valid && mm.accuracy.nic_baro);
    }

    #[test]
    fn version_2_surface() {
        let mm = decode(
            &with(
                head(1, 2),
                &[
                    (11, 11, 1),
                    (12, 12, 1),
                    (15, 15, 1),
                    (16, 16, 1),
                    (17, 19, 5),
                    (20, 20, 1),
                    (21, 24, 9),
                    (25, 26, 0),
                    (33, 40, 0xa5),
                    (53, 53, 1),
                    (54, 54, 1),
                    (55, 55, 0),
                ],
            ),
            ImfCheck::Skip,
        );
        assert!(mm.opstatus.cc_poa && mm.opstatus.cc_1090_in);
        assert!(mm.opstatus.cc_b2_low && mm.opstatus.cc_uat_in);
        assert!(mm.accuracy.nac_v_valid);
        assert_eq!(mm.accuracy.nac_v, 5);
        assert!(mm.accuracy.nic_c_valid && mm.accuracy.nic_c);
        assert!(mm.opstatus.cc_lw_valid);
        assert_eq!(mm.opstatus.cc_lw, 9);
        assert_eq!(mm.opstatus.cc_antenna_offset, 0xa5);
        assert_eq!(mm.accuracy.sil_type, SilType::PerHour);
        assert_eq!(mm.opstatus.hrd, HeadingType::Magnetic);
        assert_eq!(mm.opstatus.tah, HeadingType::Magnetic);
        // A surface message has no GVA or NIC baro.
        assert!(!mm.accuracy.gva_valid && !mm.accuracy.nic_baro_valid);
    }

    #[test]
    fn version_2_operational_mode_needs_zero_reserved_bits() {
        let mm = decode(
            &with(head(0, 2), &[(25, 26, 2), (27, 30, 0xf), (31, 32, 3)]),
            ImfCheck::Skip,
        );
        assert!(!mm.opstatus.om_acas_ra && !mm.opstatus.om_saf);
        assert!(!mm.accuracy.sda_valid);
        assert_eq!(mm.accuracy.sda, 0);
    }

    #[test]
    fn bit_56_is_the_imf_when_asked_for_every_subtype_and_version() {
        for sub in 0..8 {
            for version in [0, 1, 2, 3] {
                let fields = with(head(sub, version), &[(56, 56, 1)]);
                assert_eq!(decode(&fields, ImfCheck::Skip).addr, 0x00ab_bd47);
                let mm = decode(&fields, ImfCheck::Check);
                assert_eq!(mm.addr, 0x01ab_bd47);
                assert_eq!(mm.addrtype, AddrType::AdsrOther);
            }
        }
    }
}
