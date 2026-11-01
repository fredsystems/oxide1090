// Copyright (C) 2026 Fred Clausen
// SPDX-License-Identifier: GPL-3.0-or-later
//
// Derived from readsb's mode_s.c (`decodeESIdentAndCategory`), which carries:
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

//! Aircraft identification and category (type codes 1 to 4).

use oxide1090_log::{Category, debug_cat};
use oxide1090_modes_message::{AIS_CHARSET, ModesMessage};

use super::convert::index;
use super::me::{Me, bits};

/// The number of characters in a callsign (the C array is 16 bytes long, but
/// only these eight and a terminating NUL are written).
const CALLSIGN_LENGTH: usize = 8;

/// `decodeESIdentAndCategory`: the callsign, its validity, and the category.
pub(super) fn decode_ident_and_category(mm: &mut ModesMessage, me: Me) {
    mm.mesub = bits::<6, 8>(me);

    let codes = [
        bits::<9, 14>(me),
        bits::<15, 20>(me),
        bits::<21, 26>(me),
        bits::<27, 32>(me),
        bits::<33, 38>(me),
        bits::<39, 44>(me),
        bits::<45, 50>(me),
        bits::<51, 56>(me),
    ];
    for (slot, code) in mm.callsign.iter_mut().zip(codes) {
        *slot = AIS_CHARSET.get(index(code)).copied().unwrap_or(0);
    }
    if let Some(terminator) = mm.callsign.get_mut(CALLSIGN_LENGTH) {
        *terminator = 0;
    }

    mm.callsign_valid = mm
        .callsign
        .iter()
        .take(CALLSIGN_LENGTH)
        .all(|&character| is_valid(character));
    if !mm.callsign_valid {
        // `Modes.debug_callsign`: the characters come from the 64-character
        // AIS table, none of which is NUL, so `strlen` is always 8.
        let text: String = mm
            .callsign
            .iter()
            .take(CALLSIGN_LENGTH)
            .map(|&byte| char::from(byte))
            .collect();
        debug_cat!(
            Category::Callsign,
            "{:06x} {text:>8} (len: {})",
            mm.addr,
            text.len()
        );
    }

    mm.category = ((0x0E - mm.metype) << 4) | mm.mesub;
    mm.category_valid = true;
}

/// The characters a callsign may hold: `A-Z`, `-` to `9` (`-./0123456789`),
/// space, or `@`.
const fn is_valid(character: u8) -> bool {
    matches!(character, b'A'..=b'Z' | b'-'..=b'9' | b' ' | b'@')
}

#[cfg(test)]
mod tests {
    use oxide1090_modes_message::ModesMessage;

    use super::{decode_ident_and_category, is_valid};

    /// An ME field of a type code, a subtype, and eight 6-bit character
    /// codes.
    fn me_of(metype: u8, mesub: u8, codes: [u8; 8]) -> [u8; 7] {
        let mut value = (u64::from(metype) << 3 | u64::from(mesub)) << 48;
        for (i, code) in codes.iter().enumerate() {
            value |= u64::from(code & 0x3f) << (42 - 6 * i);
        }
        let [_, me @ ..] = value.to_be_bytes();
        me
    }

    fn decode(metype: u32, me: [u8; 7]) -> ModesMessage {
        let mut mm = ModesMessage {
            metype,
            ..ModesMessage::default()
        };
        decode_ident_and_category(&mut mm, me);
        mm
    }

    #[test]
    fn decodes_a_callsign_and_category() {
        // "KLM1023 " with TC 4, subtype 0.
        let mm = decode(4, [0x20, 0x2c, 0xc3, 0x71, 0xc3, 0x2c, 0xe0]);
        assert_eq!(&mm.callsign[..9], b"KLM1023 \0");
        assert!(mm.callsign_valid);
        assert_eq!(mm.mesub, 0);
        assert_eq!(mm.category, 0xa0);
        assert!(mm.category_valid);
    }

    #[test]
    fn category_comes_from_the_type_code_and_subtype() {
        for (metype, mesub, category) in [
            (4_u8, 0_u8, 0xa0_u32),
            (4, 7, 0xa7),
            (3, 1, 0xb1),
            (2, 5, 0xc5),
            (1, 0, 0xd0),
        ] {
            let mm = decode(u32::from(metype), me_of(metype, mesub, [1; 8]));
            assert_eq!(mm.mesub, u32::from(mesub));
            assert_eq!(mm.category, category);
        }
    }

    #[test]
    fn a_character_outside_the_valid_set_invalidates_the_callsign() {
        // Code 27 is '[', which is not valid.
        let mm = decode(4, me_of(4, 0, [1, 2, 3, 27, 5, 6, 7, 8]));
        assert_eq!(&mm.callsign[..8], b"ABC[EFGH");
        assert!(!mm.callsign_valid);
        // The category is set regardless.
        assert!(mm.category_valid);
    }

    #[test]
    fn the_bytes_past_the_terminator_are_not_touched() {
        let mut mm = ModesMessage {
            metype: 4,
            callsign: [b'x'; 16],
            ..ModesMessage::default()
        };
        decode_ident_and_category(&mut mm, me_of(4, 0, [1; 8]));
        assert_eq!(&mm.callsign[..9], b"AAAAAAAA\0");
        assert_eq!(&mm.callsign[9..], &[b'x'; 7]);
    }

    #[test]
    fn the_valid_character_set_is_the_one_in_c() {
        let valid: Vec<u8> = (0..=255).filter(|&c| is_valid(c)).collect();
        let mut expected: Vec<u8> = (b'A'..=b'Z').collect();
        expected.extend(b'-'..=b'9');
        expected.push(b' ');
        expected.push(b'@');
        expected.sort_unstable();
        assert_eq!(valid, expected);
    }
}
