// Copyright (C) 2026 Fred Clausen
// SPDX-License-Identifier: GPL-3.0-or-later
//
// Derived from readsb's mode_s.c (`decodeESAircraftStatus`), which carries:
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

//! Aircraft status (type code 28): emergency state and the ACAS RA broadcast.

use oxide1090_modes_message::ModesMessage;

use super::convert::emergency_from_bits;
use super::imf::{ImfCheck, set_imf};
use super::me::{Me, bits, flag};
use crate::fields::set_squawk_from_id13;

/// `decodeESAircraftStatus`.
pub(super) fn decode_aircraft_status(mm: &mut ModesMessage, me: Me, check_imf: ImfCheck) {
    mm.mesub = bits::<6, 8>(me);

    if mm.mesub == 1 {
        // Emergency status squawk field
        mm.emergency_valid = true;
        mm.emergency = emergency_from_bits(bits::<9, 11>(me));

        let id13_field = bits::<12, 24>(me);
        if id13_field != 0 {
            set_squawk_from_id13(mm, id13_field);
        }

        if check_imf == ImfCheck::Check && flag::<56>(me) {
            set_imf(mm);
        }
    }

    if mm.mesub == 2 {
        // ACAS RA Broadcast
        mm.acas_ra_valid = true;
    }
}

#[cfg(test)]
mod tests {
    use oxide1090_modes_message::{AddrType, Emergency, ModesMessage};

    use super::decode_aircraft_status;
    use crate::es::imf::ImfCheck;

    fn decode(me: [u8; 7], check_imf: ImfCheck) -> ModesMessage {
        let mut mm = ModesMessage {
            metype: 28,
            addr: 0x00ab_44a7,
            addrtype: AddrType::AdsrIcao,
            ..ModesMessage::default()
        };
        decode_aircraft_status(&mut mm, me, check_imf);
        mm
    }

    /// An aircraft status ME of a subtype, an emergency state, a 13-bit
    /// identity field, and the last bit.
    fn me_of(sub: u64, emergency: u64, id13: u64, last: u64) -> [u8; 7] {
        let value = 28_u64 << 51 | sub << 48 | emergency << 45 | id13 << 32 | last;
        let [_, me @ ..] = value.to_be_bytes();
        me
    }

    #[test]
    fn emergency_status_carries_the_state_and_a_squawk() {
        // sdre-rust-adsb-parser's 8DAB44A7E10289000000008922C1: no emergency,
        // squawk 25092, which is 0x6204: the octal-digit squawk 6204.
        let mm = decode([0xe1, 0x02, 0x89, 0x00, 0x00, 0x00, 0x00], ImfCheck::Skip);
        assert_eq!(mm.mesub, 1);
        assert!(mm.emergency_valid);
        assert_eq!(mm.emergency, Emergency::None);
        assert!(mm.squawk_valid);
        assert_eq!(mm.squawk_hex, 0x6204);
        assert_eq!(mm.squawk_dec, 6204);
        assert!(!mm.acas_ra_valid);
    }

    #[test]
    fn every_emergency_state_is_decoded() {
        for (bits, expected) in [
            (0, Emergency::None),
            (1, Emergency::General),
            (2, Emergency::Lifeguard),
            (3, Emergency::MinFuel),
            (4, Emergency::Nordo),
            (5, Emergency::Unlawful),
            (6, Emergency::Downed),
            (7, Emergency::Reserved),
        ] {
            let mm = decode(me_of(1, bits, 0x1800, 0), ImfCheck::Skip);
            assert_eq!(mm.emergency, expected);
        }
    }

    #[test]
    fn a_zero_identity_field_sets_no_squawk() {
        let mm = decode(me_of(1, 1, 0, 0), ImfCheck::Skip);
        assert!(mm.emergency_valid);
        assert!(!mm.squawk_valid);
    }

    #[test]
    fn subtype_two_is_an_acas_ra_broadcast() {
        let mm = decode(me_of(2, 3, 0x1800, 1), ImfCheck::Check);
        assert_eq!(mm.mesub, 2);
        assert!(mm.acas_ra_valid);
        assert!(!mm.emergency_valid);
        assert!(!mm.squawk_valid);
        assert_eq!(mm.addr, 0x00ab_44a7);
    }

    #[test]
    fn other_subtypes_set_only_the_subtype() {
        for sub in [0, 3, 7] {
            let mm = decode(me_of(sub, 3, 0x1800, 1), ImfCheck::Check);
            assert_eq!(u64::from(mm.mesub), sub);
            assert!(!mm.emergency_valid && !mm.squawk_valid && !mm.acas_ra_valid);
        }
    }

    #[test]
    fn bit_56_is_an_imf_only_for_the_emergency_subtype_when_asked() {
        let me = me_of(1, 0, 0x1800, 1);
        assert_eq!(decode(me, ImfCheck::Skip).addr, 0x00ab_44a7);
        let checked = decode(me, ImfCheck::Check);
        assert_eq!(checked.addr, 0x01ab_44a7);
        assert_eq!(checked.addrtype, AddrType::AdsrOther);
        assert_eq!(
            decode(me_of(1, 0, 0x1800, 0), ImfCheck::Check).addr,
            0x00ab_44a7
        );
    }
}
