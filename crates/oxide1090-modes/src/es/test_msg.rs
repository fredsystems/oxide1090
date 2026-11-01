// Copyright (C) 2026 Fred Clausen
// SPDX-License-Identifier: GPL-3.0-or-later
//
// Derived from readsb's mode_s.c (`decodeESTestMessage`), which carries:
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

//! The extended squitter test message (type code 23).

use oxide1090_modes_message::ModesMessage;

use super::me::{Me, bits};
use crate::fields::set_squawk_from_id13;

/// `decodeESTestMessage`: subtype 7 carries a squawk (see 1090-WP-15-20).
pub(super) fn decode_test_message(mm: &mut ModesMessage, me: Me) {
    mm.mesub = bits::<6, 8>(me);

    if mm.mesub == 7 {
        let id13_field = bits::<9, 21>(me);
        if id13_field != 0 {
            set_squawk_from_id13(mm, id13_field);
        }
    }
}

#[cfg(test)]
mod tests {
    use oxide1090_modes_message::ModesMessage;

    use super::decode_test_message;

    fn decode(me: [u8; 7]) -> ModesMessage {
        let mut mm = ModesMessage {
            metype: 23,
            ..ModesMessage::default()
        };
        decode_test_message(&mut mm, me);
        mm
    }

    /// A test message ME of a subtype and a 13-bit identity field.
    fn me_of(sub: u64, id13: u64) -> [u8; 7] {
        let value = 23_u64 << 51 | sub << 48 | id13 << 35;
        let [_, me @ ..] = value.to_be_bytes();
        me
    }

    #[test]
    fn subtype_seven_carries_a_squawk() {
        // A1 and C1: squawk 1010.
        let mm = decode(me_of(7, 0x1800));
        assert_eq!(mm.mesub, 7);
        assert!(mm.squawk_valid);
        assert_eq!(mm.squawk_hex, 0x1010);
        assert_eq!(mm.squawk_dec, 1010);
    }

    #[test]
    fn a_zero_identity_field_sets_no_squawk() {
        let mm = decode(me_of(7, 0));
        assert_eq!(mm.mesub, 7);
        assert!(!mm.squawk_valid);
    }

    #[test]
    fn other_subtypes_set_only_the_subtype() {
        for sub in [0, 1, 6] {
            let mm = decode(me_of(sub, 0x1800));
            assert_eq!(u64::from(mm.mesub), sub);
            assert!(!mm.squawk_valid);
        }
    }
}
