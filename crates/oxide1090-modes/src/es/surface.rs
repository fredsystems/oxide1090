// Copyright (C) 2026 Fred Clausen
// SPDX-License-Identifier: GPL-3.0-or-later
//
// Derived from readsb's mode_s.c (`decodeESSurfacePosition`), which carries:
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

//! Surface position and movement (type codes 5 to 8).

use oxide1090_modes_message::{AirGround, CprType, HeadingType, ModesMessage};

use super::convert::narrow;
use super::imf::{ImfCheck, set_imf};
use super::me::{Me, bits, flag};
use super::movement::{decode_movement_field_v0, decode_movement_field_v2};

/// `decodeESSurfacePosition`: the movement, the heading or track, and the raw
/// CPR fields (never decoded to a position here).
pub(super) fn decode_surface_position(mm: &mut ModesMessage, me: Me, check_imf: ImfCheck) {
    mm.airground = AirGround::Ground; // definitely.
    mm.cpr_valid = true;
    mm.cpr_type = CprType::Surface;

    // 6-12: Movement
    let movement = bits::<6, 12>(me);
    if movement > 0 && movement < 125 {
        mm.gs_valid = true;
        // assumed v0 until told otherwise
        mm.gs.v0 = decode_movement_field_v0(movement);
        mm.gs.selected = mm.gs.v0;
        mm.gs.v2 = decode_movement_field_v2(movement);
    }

    // 13: Heading/track status
    // 14-20: Heading/track
    if flag::<13>(me) {
        mm.heading_valid = true;
        mm.heading = narrow(f64::from(bits::<14, 20>(me)) * 360.0 / 128.0);
        mm.heading_type = HeadingType::TrackOrHeading;
    }

    // 21: IMF or T flag
    if check_imf == ImfCheck::Check && flag::<21>(me) {
        set_imf(mm);
    }

    // 22: F flag (odd/even)
    mm.cpr_odd = flag::<22>(me);

    // 23-39: CPR encoded latitude
    mm.cpr_lat = bits::<23, 39>(me);
    // 40-56: CPR encoded longitude
    mm.cpr_lon = bits::<40, 56>(me);
}

#[cfg(test)]
mod tests {
    use oxide1090_modes_message::{AddrType, AirGround, CprType, HeadingType, ModesMessage};

    use super::decode_surface_position;
    use crate::es::imf::ImfCheck;

    /// The ME of `8CAAC4BB401C0175F7E88A134707` (sdre-rust-adsb-parser's
    /// surface position vector): type code 8, movement 1, heading 64/128,
    /// even, CPR latitude 47867, longitude 125066.
    const SURFACE_ME: [u8; 7] = [0x40, 0x1c, 0x01, 0x75, 0xf7, 0xe8, 0x8a];

    fn decode(me: [u8; 7], check_imf: ImfCheck) -> ModesMessage {
        let mut mm = ModesMessage {
            metype: u32::from(me[0] >> 3),
            addr: 0x00aa_c4bb,
            addrtype: AddrType::TisbIcao,
            ..ModesMessage::default()
        };
        decode_surface_position(&mut mm, me, check_imf);
        mm
    }

    #[test]
    fn decodes_a_surface_position() {
        let mm = decode(SURFACE_ME, ImfCheck::Skip);
        assert_eq!(mm.airground, AirGround::Ground);
        assert!(mm.cpr_valid);
        assert_eq!(mm.cpr_type, CprType::Surface);
        // Movement 1 is "stopped": a valid speed of zero.
        assert!(mm.gs_valid);
        assert_eq!(mm.gs.v0.to_bits(), 0);
        assert_eq!(mm.gs.v2.to_bits(), 0);
        assert_eq!(mm.gs.selected.to_bits(), 0);
        assert!(mm.heading_valid);
        assert_eq!(mm.heading, 180.0);
        assert_eq!(mm.heading_type, HeadingType::TrackOrHeading);
        assert!(!mm.cpr_odd);
        assert_eq!(mm.cpr_lat, 47867);
        assert_eq!(mm.cpr_lon, 125_066);
        assert_eq!(mm.addr, 0x00aa_c4bb);
    }

    #[test]
    fn movement_sets_both_speed_interpretations() {
        // Movement 3: v0 and v2 differ.
        let mut me = SURFACE_ME;
        me[1] = (me[1] & 0x0f) | 0x30;
        let mm = decode(me, ImfCheck::Skip);
        assert!(mm.gs_valid);
        assert_eq!(mm.gs.v0, 0.3125);
        assert_ne!(mm.gs.v0, mm.gs.v2);
        assert_eq!(mm.gs.selected, mm.gs.v0);
    }

    #[test]
    fn the_imf_bit_is_read_only_when_asked() {
        let mut me = SURFACE_ME;
        me[2] |= 0x08; // bit 21
        let skipped = decode(me, ImfCheck::Skip);
        assert_eq!(skipped.addr, 0x00aa_c4bb);
        let checked = decode(me, ImfCheck::Check);
        assert_eq!(checked.addr, 0x01aa_c4bb);
        assert_eq!(checked.addrtype, AddrType::TisbTrackfile);
        // Without the bit nothing changes.
        let clear = decode(SURFACE_ME, ImfCheck::Check);
        assert_eq!(clear.addr, 0x00aa_c4bb);
    }
}
