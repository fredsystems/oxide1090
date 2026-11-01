// Copyright (C) 2026 Fred Clausen
// SPDX-License-Identifier: GPL-3.0-or-later
//
// Derived from readsb's mode_s.c (`decodeESAirbornePosition`), which carries:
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

//! Airborne position and altitude (type codes 0, 9 to 18, and 20 to 22).

use oxide1090_modeac::INVALID_ALTITUDE;
use oxide1090_modes_message::{AirGround, CprType, ModesMessage};

use super::imf::{ImfCheck, set_imf};
use super::me::{Me, bits, flag};
use crate::fields::decode_ac12_field;
use crate::stats::DecodeStats;

/// `decodeESAirbornePosition`: the surveillance status, the altitude, and the
/// raw CPR fields (never decoded to a position here).
///
/// Counts into `stats.cpr_filtered` a message the CPR filter drops. The
/// altitude is skipped for an aircraft already known to be on the ground,
/// which the capability field of the DF17 set before this runs.
pub(super) fn decode_airborne_position(
    mm: &mut ModesMessage,
    me: Me,
    check_imf: ImfCheck,
    stats: &mut DecodeStats,
) {
    decode_surveillance_status(mm, me);

    // 8: IMF or NIC supplement-B
    if check_imf == ImfCheck::Check {
        if flag::<8>(me) {
            set_imf(mm);
        }
    } else {
        // NIC-B (v2) or SAF (v0/v1)
        mm.accuracy.nic_b_valid = true;
        mm.accuracy.nic_b = flag::<8>(me);
    }

    // 9-20: altitude
    let ac12_field = bits::<9, 20>(me);

    if mm.metype == 0 {
        // no position information
    } else {
        // 21: T flag (UTC sync or not)
        // 22: F flag (odd or even)
        // 23-39: CPR encoded latitude
        // 40-56: CPR encoded longitude

        mm.cpr_lat = bits::<23, 39>(me);
        mm.cpr_lon = bits::<40, 56>(me);

        // Catch some common failure modes and don't mark them as valid
        // (so they won't be used for positioning)
        if ac12_field == 0 && mm.cpr_lon == 0 && mm.cpr_lat.trailing_zeros() >= 12 /* (cpr_lat & 0x0fff) == 0 */ && mm.metype == 15
        {
            // Seen from at least:
            //   400F3F (Eurocopter ECC155 B1) - Bristow Helicopters
            //   4008F3 (BAE ATP) - Atlantic Airlines
            //   400648 (BAE ATP) - Atlantic Airlines
            // altitude == 0, longitude == 0, type == 15 and zeros in latitude LSB.
            // Can alternate with valid reports having type == 14
            stats.cpr_filtered += 1;
        } else {
            // Otherwise, assume it's valid.
            mm.cpr_valid = true;
            mm.cpr_type = CprType::Airborne;
            mm.cpr_odd = flag::<22>(me);
        }
    }

    // Only attempt to decode if a valid (non zero) altitude is present and not on ground
    if ac12_field != 0 && mm.airground != AirGround::Ground {
        let altitude = decode_ac12_field(ac12_field);
        if altitude.altitude != INVALID_ALTITUDE {
            mm.alt_q_bit = altitude.q_bit;
            if matches!(mm.metype, 20..=22) {
                mm.geom_alt = altitude.altitude;
                mm.geom_alt_unit = altitude.unit;
                mm.geom_alt_valid = true;
            } else {
                mm.baro_alt = altitude.altitude;
                mm.baro_alt_unit = altitude.unit;
                mm.baro_alt_valid = true;
            }
        }
    }
}

/// 6-7: surveillance status.
fn decode_surveillance_status(mm: &mut ModesMessage, me: Me) {
    match bits::<6, 7>(me) {
        0 => {
            // no status
            mm.alert_valid = true;
            mm.spi_valid = true;
            mm.alert = false;
            mm.spi = false;
        }
        1 | 2 => {
            // permanent alert, temporary alert
            mm.alert_valid = true;
            mm.alert = true;
            // states 1/2 override state 3, so we don't know SPI status here.
        }
        3 => {
            // SPI
            // we know there's no alert in this case
            mm.alert_valid = true;
            mm.spi_valid = true;
            mm.alert = false;
            mm.spi = true;
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use oxide1090_modes_message::{AddrType, AirGround, AltitudeUnit, CprType, ModesMessage};

    use super::decode_airborne_position;
    use crate::es::imf::ImfCheck;
    use crate::stats::DecodeStats;

    /// The ME of sdre-rust-adsb-parser's `8FA4955D597D8288F8C756559A37`:
    /// type code 11, surveillance 0, NIC-B 1, 24000 ft, even, CPR 83068 /
    /// 51030.
    const POSITION_ME: [u8; 7] = [0x59, 0x7d, 0x82, 0x88, 0xf8, 0xc7, 0x56];

    fn run(me: [u8; 7], airground: AirGround, check_imf: ImfCheck) -> (ModesMessage, DecodeStats) {
        let mut mm = ModesMessage {
            metype: u32::from(me[0] >> 3),
            addr: 0x00a4_955d,
            addrtype: AddrType::TisbIcao,
            airground,
            ..ModesMessage::default()
        };
        let mut stats = DecodeStats::default();
        decode_airborne_position(&mut mm, me, check_imf, &mut stats);
        (mm, stats)
    }

    /// An airborne position ME from its fields.
    fn me_of(
        metype: u64,
        status: u64,
        imf: u64,
        alt: u64,
        odd: u64,
        lat: u64,
        lon: u64,
    ) -> [u8; 7] {
        let value =
            metype << 51 | status << 49 | imf << 48 | alt << 36 | odd << 34 | lat << 17 | lon;
        let [_, me @ ..] = value.to_be_bytes();
        me
    }

    #[test]
    fn decodes_a_barometric_position() {
        let (mm, stats) = run(POSITION_ME, AirGround::Invalid, ImfCheck::Skip);
        assert_eq!(stats, DecodeStats::default());
        assert!(mm.alert_valid && mm.spi_valid);
        assert!(!mm.alert && !mm.spi);
        assert!(mm.accuracy.nic_b_valid);
        assert!(mm.accuracy.nic_b);
        assert!(mm.cpr_valid);
        assert_eq!(mm.cpr_type, CprType::Airborne);
        assert!(!mm.cpr_odd);
        assert_eq!(mm.cpr_lat, 83068);
        assert_eq!(mm.cpr_lon, 51030);
        assert!(mm.alt_q_bit);
        assert!(mm.baro_alt_valid);
        assert_eq!(mm.baro_alt, 24000);
        assert_eq!(mm.baro_alt_unit, AltitudeUnit::Feet);
        assert!(!mm.geom_alt_valid);
    }

    #[test]
    fn surveillance_status_sets_alert_and_spi() {
        for (status, alert_valid, alert, spi_valid, spi) in [
            (0, true, false, true, false),
            (1, true, true, false, false),
            (2, true, true, false, false),
            (3, true, false, true, true),
        ] {
            let (mm, _) = run(
                me_of(11, status, 0, 0xc38, 0, 1, 1),
                AirGround::Invalid,
                ImfCheck::Skip,
            );
            assert_eq!(
                (mm.alert_valid, mm.alert, mm.spi_valid, mm.spi),
                (alert_valid, alert, spi_valid, spi),
                "status {status}"
            );
        }
    }

    #[test]
    fn geometric_altitude_types_set_the_geometric_altitude() {
        for metype in [20, 21, 22] {
            let (mm, _) = run(
                me_of(metype, 0, 0, 0xc38, 1, 5, 6),
                AirGround::Invalid,
                ImfCheck::Skip,
            );
            assert!(mm.geom_alt_valid, "type {metype}");
            assert_eq!(mm.geom_alt, 38000);
            assert_eq!(mm.geom_alt_unit, AltitudeUnit::Feet);
            assert!(!mm.baro_alt_valid);
            assert!(mm.cpr_odd);
            assert!(mm.alt_q_bit);
        }
    }

    #[test]
    fn type_zero_has_an_altitude_but_no_position() {
        let (mm, stats) = run(
            me_of(0, 0, 0, 0xc38, 1, 1234, 5678),
            AirGround::Invalid,
            ImfCheck::Skip,
        );
        assert!(!mm.cpr_valid);
        assert_eq!((mm.cpr_lat, mm.cpr_lon), (0, 0));
        assert_eq!(mm.cpr_type, CprType::Invalid);
        assert!(mm.baro_alt_valid);
        assert_eq!(stats, DecodeStats::default());
    }

    #[test]
    fn the_type_15_zero_pattern_is_filtered_and_counted() {
        // altitude 0, longitude 0, zeros in the low 12 bits of latitude.
        let me = me_of(15, 0, 0, 0, 1, 0x1_f000, 0);
        let (mm, stats) = run(me, AirGround::Invalid, ImfCheck::Skip);
        assert_eq!(stats.cpr_filtered, 1);
        assert!(!mm.cpr_valid);
        assert_eq!(mm.cpr_type, CprType::Invalid);
        assert!(!mm.cpr_odd);
        // The raw fields are stored all the same.
        assert_eq!(mm.cpr_lat, 0x1_f000);
        assert_eq!(mm.cpr_lon, 0);

        // Any one thing different and the message is kept.
        for me in [
            me_of(14, 0, 0, 0, 1, 0x1_f000, 0),
            me_of(15, 0, 0, 0, 1, 0x1_f001, 0),
            me_of(15, 0, 0, 0, 1, 0x1_f000, 1),
            me_of(15, 0, 0, 0x10, 1, 0x1_f000, 0),
        ] {
            let (mm, stats) = run(me, AirGround::Invalid, ImfCheck::Skip);
            assert_eq!(stats.cpr_filtered, 0);
            assert!(mm.cpr_valid);
        }
    }

    #[test]
    fn no_altitude_is_decoded_for_an_aircraft_on_the_ground() {
        let (mm, _) = run(POSITION_ME, AirGround::Ground, ImfCheck::Skip);
        assert!(!mm.baro_alt_valid);
        assert!(!mm.alt_q_bit);
        // The position is still stored.
        assert!(mm.cpr_valid);
        for airground in [AirGround::Airborne, AirGround::Uncertain] {
            assert!(run(POSITION_ME, airground, ImfCheck::Skip).0.baro_alt_valid);
        }
    }

    #[test]
    fn an_invalid_altitude_is_not_stored_and_does_not_set_the_q_bit() {
        // A Gillham code that is not a valid Mode C value (see fields.rs).
        let (mm, _) = run(
            me_of(11, 0, 0, 0x400, 0, 1, 1),
            AirGround::Invalid,
            ImfCheck::Skip,
        );
        assert!(!mm.baro_alt_valid);
        assert!(!mm.alt_q_bit);
        // A zero altitude field is not decoded at all.
        let (mm, _) = run(
            me_of(11, 0, 0, 0, 0, 1, 1),
            AirGround::Invalid,
            ImfCheck::Skip,
        );
        assert!(!mm.baro_alt_valid);
    }

    #[test]
    fn bit_eight_is_nic_b_or_imf() {
        let me = me_of(11, 0, 1, 0xc38, 0, 1, 1);

        let (skipped, _) = run(me, AirGround::Invalid, ImfCheck::Skip);
        assert!(skipped.accuracy.nic_b_valid && skipped.accuracy.nic_b);
        assert_eq!(skipped.addr, 0x00a4_955d);

        let (checked, _) = run(me, AirGround::Invalid, ImfCheck::Check);
        assert!(!checked.accuracy.nic_b_valid && !checked.accuracy.nic_b);
        assert_eq!(checked.addr, 0x01a4_955d);
        assert_eq!(checked.addrtype, AddrType::TisbTrackfile);

        let (clear, _) = run(
            me_of(11, 0, 0, 0xc38, 0, 1, 1),
            AirGround::Invalid,
            ImfCheck::Check,
        );
        assert_eq!(clear.addr, 0x00a4_955d);
        assert!(!clear.accuracy.nic_b_valid);
    }
}
