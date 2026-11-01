// Copyright (C) 2026 Fred Clausen
// SPDX-License-Identifier: GPL-3.0-or-later
//
// Derived from readsb's mode_s.c (`decodeExtendedSquitter`), which carries:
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

//! The extended squitter decoders: the ME field of DF17 and DF18 frames
//! (`decodeExtendedSquitter` and the sub-decoders it dispatches to).
//!
//! The ME type code selects the sub-decoder, one module each:
//!
//! | Type code            | Decoder        | Module       |
//! | -------------------- | -------------- | ------------ |
//! | 1 to 4               | identification | `ident`      |
//! | 5 to 8               | surface        | `surface`    |
//! | 0, 9 to 18, 20 to 22 | airborne       | `airborne`   |
//! | 19                   | velocity       | `velocity`   |
//! | 23                   | test message   | `test_msg`   |
//! | 28                   | status         | `status`     |
//! | 29                   | target state   | `target`     |
//! | 31                   | operational    | `opstatus`   |
//!
//! The others (24, 25 to 27, 30) do nothing. `movement` is the surface
//! movement scale, `imf` the non-ICAO address flag, `me` the bit accessors,
//! and `convert` the numeric conversions the decoders share.
//!
//! These decoders store the raw CPR fields and nothing more: position
//! decoding is `oxide1090-cpr`'s, called by the tracking layer.

mod airborne;
mod convert;
mod ident;
mod imf;
mod me;
mod movement;
mod opstatus;
mod status;
mod surface;
mod target;
mod test_msg;
mod velocity;

use oxide1090_modes_message::{AddrType, DataSource, ModesMessage};

use self::airborne::decode_airborne_position;
use self::ident::decode_ident_and_category;
pub(crate) use self::imf::NON_ICAO_ADDRESS;
use self::imf::{ImfCheck, set_imf};
use self::me::{bits, flag};
use self::opstatus::decode_operational_status;
use self::status::decode_aircraft_status;
use self::surface::decode_surface_position;
use self::target::decode_target_status;
use self::test_msg::decode_test_message;
use self::velocity::decode_airborne_velocity;
use crate::stats::DecodeStats;

/// Decodes the ME field of a DF17 or DF18 frame (`decodeExtendedSquitter`).
///
/// Reads `mm.me`, `mm.msgtype`, `mm.cf`, and for the airborne position
/// `mm.airground`; sets `metype`, and for DF18 the address type, source, and
/// non-ICAO address flag its control field implies. A DF18 whose control
/// field is 3 (coarse TIS-B) or one this decoder does not know stops there,
/// with `mesub` unset. `stats` counts the airborne positions the CPR filter
/// drops.
pub(crate) fn decode_extended_squitter(mm: &mut ModesMessage, stats: &mut DecodeStats) {
    let me = mm.me;
    let metype = bits::<1, 5>(me);
    mm.metype = metype;
    let mut check_imf = ImfCheck::Skip;

    // Check CF on DF18 to work out the format of the ES and whether we need to look for an IMF bit
    if mm.msgtype == 18 {
        match mm.cf {
            0 => {
                // ADS-B Message from a non-transponder device, AA field holds 24-bit ICAO aircraft address
                mm.addrtype = AddrType::AdsbIcaoNt;
                mm.source = DataSource::Nt;
            }

            1 => {
                // Reserved for ADS-B Message in which the AA field holds anonymous address or ground vehicle address or fixed obstruction address
                mm.addrtype = AddrType::AdsbOther;
                mm.addr |= NON_ICAO_ADDRESS;
            }

            2 => {
                // Fine TIS-B Message
                // IMF=0: AA field contains the 24-bit ICAO aircraft address
                // IMF=1: AA field contains the 12-bit Mode A code followed by a 12-bit track file number
                mm.source = DataSource::Tisb;
                mm.addrtype = AddrType::TisbIcao;
                check_imf = ImfCheck::Check;
            }

            3 => {
                //   Coarse TIS-B airborne position and velocity.
                // IMF=0: AA field contains the 24-bit ICAO aircraft address
                // IMF=1: AA field contains the 12-bit Mode A code followed by a 12-bit track file number

                // For now we only look at the IMF bit.
                mm.source = DataSource::Tisb;
                mm.addrtype = AddrType::TisbIcao;
                if flag::<1>(me) {
                    set_imf(mm);
                }
                return;
            }

            5 => {
                // Fine TIS-B Message, AA field contains a non-ICAO 24-bit address
                mm.addrtype = AddrType::TisbOther;
                mm.source = DataSource::Tisb;
                mm.addr |= NON_ICAO_ADDRESS;
            }

            6 => {
                // Rebroadcast of ADS-B Message from an alternate data link
                // IMF=0: AA field holds 24-bit ICAO aircraft address
                // IMF=1: AA field holds anonymous address or ground vehicle address or fixed obstruction address
                mm.addrtype = AddrType::AdsrIcao;
                mm.source = DataSource::Adsr;
                check_imf = ImfCheck::Check;
            }

            _ => {
                // All others, we don't know the format.
                mm.addrtype = AddrType::Unknown;
                mm.addr |= NON_ICAO_ADDRESS; // assume non-ICAO
                return;
            }
        }
    }

    match metype {
        1..=4 => decode_ident_and_category(mm, me),

        19 => decode_airborne_velocity(mm, me, check_imf),

        5..=8 => decode_surface_position(mm, me, check_imf),

        // Airborne position, baro altitude only (0), baro (9 to 18), or
        // geometric altitude, height above the ellipsoid or MSL (20 to 22)
        0 | 9..=18 | 20..=22 => decode_airborne_position(mm, me, check_imf, stats),

        23 => decode_test_message(mm, me),

        // 24: Reserved for Surface System Status
        28 => decode_aircraft_status(mm, me, check_imf),

        29 => decode_target_status(mm, me, check_imf),

        // 30: Aircraft Operational Coordination
        31 => decode_operational_status(mm, me, check_imf),

        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use oxide1090_modes_message::{
        AddrType, AirGround, CprType, DataSource, HeadingType, ModesMessage,
    };

    use super::decode_extended_squitter;
    use crate::es::me::build;
    use crate::stats::DecodeStats;

    const ADDR: u32 = 0x0012_3456;

    fn message(msgtype: i32, cf: u32, me: [u8; 7]) -> ModesMessage {
        ModesMessage {
            msgtype,
            cf,
            me,
            addr: ADDR,
            addrtype: AddrType::AdsbIcao,
            source: DataSource::Adsb,
            ..ModesMessage::default()
        }
    }

    fn decode_with(mm: &mut ModesMessage) -> DecodeStats {
        let mut stats = DecodeStats::default();
        decode_extended_squitter(mm, &mut stats);
        stats
    }

    fn decode(msgtype: i32, cf: u32, me: [u8; 7]) -> ModesMessage {
        let mut mm = message(msgtype, cf, me);
        decode_with(&mut mm);
        mm
    }

    /// An ME of type code `metype` with the given other fields.
    fn me_of(metype: u64, fields: &[(u32, u32, u64)]) -> [u8; 7] {
        let mut all = vec![(1, 5, metype)];
        all.extend_from_slice(fields);
        build(&all)
    }

    #[test]
    fn the_type_code_selects_the_decoder() {
        // A field each decoder sets that no other does.
        let ident = decode(17, 0, me_of(4, &[(6, 8, 3)]));
        assert!(ident.category_valid && ident.callsign_valid);
        assert_eq!(ident.category, 0xa3);

        for metype in 5..=8 {
            let surface = decode(17, 0, me_of(metype, &[(13, 13, 1), (14, 20, 64)]));
            assert_eq!(surface.cpr_type, CprType::Surface, "type {metype}");
            assert_eq!(surface.airground, AirGround::Ground);
            assert_eq!(surface.heading_type, HeadingType::TrackOrHeading);
        }

        for metype in [0, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 20, 21, 22] {
            let airborne = decode(17, 0, me_of(metype, &[(9, 20, 0xc38), (23, 39, 1)]));
            assert!(airborne.accuracy.nic_b_valid, "type {metype}");
            assert_eq!(airborne.metype, u32::try_from(metype).unwrap());
            assert_eq!(airborne.cpr_type == CprType::Airborne, metype != 0);
            assert_eq!(
                airborne.geom_alt_valid,
                matches!(metype, 20..=22),
                "type {metype}"
            );
            assert_eq!(airborne.baro_alt_valid, !matches!(metype, 20..=22));
        }

        let velocity = decode(17, 0, me_of(19, &[(6, 8, 1), (11, 13, 3)]));
        assert!(velocity.accuracy.nac_v_valid);
        assert_eq!(velocity.accuracy.nac_v, 3);

        let test = decode(17, 0, me_of(23, &[(6, 8, 7), (9, 21, 0x1800)]));
        assert_eq!(test.squawk_dec, 1010);

        let status = decode(17, 0, me_of(28, &[(6, 8, 2)]));
        assert!(status.acas_ra_valid);

        let target = decode(17, 0, me_of(29, &[(6, 7, 1), (40, 43, 5)]));
        assert!(target.accuracy.nac_p_valid);
        assert_eq!(target.mesub, 1);

        let operational = decode(17, 0, me_of(31, &[(6, 8, 0), (41, 43, 2)]));
        assert!(operational.opstatus.valid);
        assert_eq!(operational.opstatus.version, 2);
    }

    #[test]
    fn type_codes_without_a_decoder_set_only_the_type_code() {
        for metype in [24, 25, 26, 27, 30] {
            let mm = decode(17, 0, me_of(metype, &[(6, 56, 0x1_ffff_ffff_ffff)]));
            let expected = ModesMessage {
                metype: u32::try_from(metype).unwrap(),
                me: mm.me,
                ..message(17, 0, mm.me)
            };
            assert_eq!(mm, expected, "type {metype}");
        }
    }

    #[test]
    fn every_type_code_decodes_without_a_panic_and_sets_the_type_code() {
        for metype in 0..32 {
            for fill in [0_u64, 0x7_ffff_ffff_ffff, 0x2_aaaa_aaaa_aaaa] {
                for (msgtype, cf) in [(17, 0), (18, 0), (18, 2), (18, 6)] {
                    let mm = decode(msgtype, cf, me_of(metype, &[(6, 56, fill)]));
                    assert_eq!(mm.metype, u32::try_from(metype).unwrap());
                }
            }
        }
    }

    #[test]
    fn a_df17_keeps_its_address_and_types() {
        let mm = decode(17, 5, me_of(4, &[]));
        assert_eq!(mm.addr, ADDR);
        assert_eq!(mm.addrtype, AddrType::AdsbIcao);
        assert_eq!(mm.source, DataSource::Adsb);
    }

    #[test]
    fn df18_control_fields_set_the_address_type_and_source() {
        // (control field, address type, source, address)
        for (cf, addrtype, source, addr) in [
            (0, AddrType::AdsbIcaoNt, DataSource::Nt, ADDR),
            (1, AddrType::AdsbOther, DataSource::Adsb, ADDR | 0x0100_0000),
            (2, AddrType::TisbIcao, DataSource::Tisb, ADDR),
            (3, AddrType::TisbIcao, DataSource::Tisb, ADDR),
            (5, AddrType::TisbOther, DataSource::Tisb, ADDR | 0x0100_0000),
            (6, AddrType::AdsrIcao, DataSource::Adsr, ADDR),
            (4, AddrType::Unknown, DataSource::Adsb, ADDR | 0x0100_0000),
            (7, AddrType::Unknown, DataSource::Adsb, ADDR | 0x0100_0000),
        ] {
            let mm = decode(18, cf, me_of(4, &[(6, 8, 1)]));
            assert_eq!(mm.addrtype, addrtype, "CF {cf}");
            assert_eq!(mm.source, source, "CF {cf}");
            assert_eq!(mm.addr, addr, "CF {cf}");
            assert_eq!(mm.metype, 4, "CF {cf}");
        }
    }

    #[test]
    fn df18_with_an_unusable_control_field_stops_before_the_message_is_decoded() {
        for cf in [3, 4, 7] {
            let mm = decode(18, cf, me_of(4, &[(6, 8, 1)]));
            assert_eq!(mm.mesub, 0, "CF {cf}");
            assert!(!mm.category_valid && !mm.callsign_valid, "CF {cf}");
        }
        // The ones it can use are decoded.
        for cf in [0, 1, 2, 5, 6] {
            assert_eq!(decode(18, cf, me_of(4, &[(6, 8, 1)])).mesub, 1, "CF {cf}");
        }
    }

    #[test]
    fn coarse_tisb_reads_the_imf_from_the_first_me_bit() {
        // The first ME bit is also the top bit of the type code.
        let with_imf = decode(18, 3, me_of(16, &[]));
        assert_eq!(with_imf.metype, 16);
        assert_eq!(with_imf.addr, ADDR | 0x0100_0000);
        assert_eq!(with_imf.addrtype, AddrType::TisbTrackfile);
        assert_eq!(with_imf.source, DataSource::Tisb);

        let without = decode(18, 3, me_of(15, &[]));
        assert_eq!(without.addr, ADDR);
        assert_eq!(without.addrtype, AddrType::TisbIcao);
    }

    #[test]
    fn only_fine_tisb_and_adsr_look_for_the_imf_in_the_message() {
        // Surface position IMF/T flag, bit 21.
        for (cf, checked) in [(0, false), (1, false), (2, true), (5, false), (6, true)] {
            let mm = decode(18, cf, me_of(6, &[(21, 21, 1)]));
            let flagged = mm.addr & 0x0100_0000 != 0;
            // CF 1 and 5 flag the address themselves.
            let expected = checked || matches!(cf, 1 | 5);
            assert_eq!(flagged, expected, "CF {cf}");
            if checked {
                assert_eq!(
                    mm.addrtype,
                    if cf == 2 {
                        AddrType::TisbTrackfile
                    } else {
                        AddrType::AdsrOther
                    }
                );
            }
        }
    }

    #[test]
    fn a_df17_never_looks_for_the_imf() {
        let mm = decode(17, 0, me_of(6, &[(21, 21, 1)]));
        assert_eq!(mm.addr, ADDR);
        assert_eq!(mm.addrtype, AddrType::AdsbIcao);
    }

    #[test]
    fn the_cpr_filter_is_counted_in_the_stats() {
        let mut mm = message(17, 0, me_of(15, &[(23, 39, 0x1_f000), (22, 22, 1)]));
        let stats = decode_with(&mut mm);
        assert_eq!(stats.cpr_filtered, 1);
        assert!(!mm.cpr_valid);
        let mut stats = stats;
        let mut again = message(17, 0, me_of(15, &[(23, 39, 0x1_f000)]));
        decode_extended_squitter(&mut again, &mut stats);
        assert_eq!(stats.cpr_filtered, 2);
    }

    #[test]
    fn the_altitude_of_a_position_waits_for_the_capability_to_say_airborne() {
        // The same frame as a DF17 whose CA put the aircraft on the ground.
        let me = me_of(11, &[(9, 20, 0xc38), (23, 39, 1)]);
        let mut on_ground = message(17, 0, me);
        on_ground.airground = AirGround::Ground;
        decode_with(&mut on_ground);
        assert!(!on_ground.baro_alt_valid);
        assert!(decode(17, 0, me).baro_alt_valid);
    }
}
