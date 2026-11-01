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

//! BDS 2,0: aircraft identification.

use oxide1090_log::{Category, debug_cat};
use oxide1090_modes_message::{AIS_CHARSET, CommBFormat, ModesMessage};

use crate::convert::index;
use crate::field::{Mb, bits};
use crate::store::Store;

/// `decodeBDS20`: 8 plus 6 per character when all eight characters of the
/// callsign are in the valid set, otherwise 0.
///
/// A rejected callsign is reported on the `Callsign` debug category with
/// readsb's wording (`--debug=c`), during scoring as in C.
pub(crate) fn decode(mm: &mut ModesMessage, storing: Store) -> i32 {
    // BDS identifier
    if mm.mb.first() != Some(&0x20) {
        return 0;
    }

    let callsign = characters(mm.mb);

    // score based on number of valid characters
    let mut score = 8;
    for &character in &callsign {
        if is_valid(character) {
            // valid chars
            score += 6;
        } else {
            // Invalid
            report_rejected(mm.addr, callsign);
            return 0;
        }
    }

    if storing.is_yes() {
        mm.commb_format = CommBFormat::AircraftIdent;
        // C copies all 16 bytes of its local, whose bytes 9..15 are
        // uninitialised stack; the tail is zero here.
        let mut stored = [0; 16];
        stored
            .iter_mut()
            .zip(callsign)
            .for_each(|(to, from)| *to = from);
        mm.callsign = stored;
        mm.callsign_valid = true;
    }

    score
}

/// The eight AIS characters at bits 9-56, six bits each.
fn characters(mb: Mb) -> [u8; 8] {
    [
        ais(bits::<9, 14>(mb)),
        ais(bits::<15, 20>(mb)),
        ais(bits::<21, 26>(mb)),
        ais(bits::<27, 32>(mb)),
        ais(bits::<33, 38>(mb)),
        ais(bits::<39, 44>(mb)),
        ais(bits::<45, 50>(mb)),
        ais(bits::<51, 56>(mb)),
    ]
}

/// `ais_charset[code]`; `code` is six bits, so always in the table (the NUL
/// fallback would be rejected as invalid).
fn ais(code: u32) -> u8 {
    AIS_CHARSET.get(index(code)).copied().unwrap_or(0)
}

/// `A-Z`, `-` to `9` (`-./0123456789`), space, or `@`.
const fn is_valid(character: u8) -> bool {
    matches!(character, b'A'..=b'Z' | b'-'..=b'9' | b' ' | b'@')
}

/// readsb's `fprintf(stderr, "%06x %8s (len: %d)\n", mm->addr, callsign,
/// (int) strlen(callsign))` for a rejected callsign.
fn report_rejected(addr: u32, callsign: [u8; 8]) {
    debug_cat!(Category::Callsign, "{}", rejected_line(addr, callsign));
}

/// The text of the rejected-callsign line, without its newline.
///
/// The characters come from the 64-character AIS table, none of which is NUL,
/// so the C string is always the full eight bytes.
fn rejected_line(addr: u32, callsign: [u8; 8]) -> String {
    let length = callsign.iter().take_while(|&&byte| byte != 0).count();
    let text: String = callsign
        .iter()
        .take_while(|&&byte| byte != 0)
        .map(|&byte| char::from(byte))
        .collect();
    format!("{addr:06x} {text:>8} (len: {length})")
}

#[cfg(test)]
mod tests {
    use oxide1090_modes_message::{CommBFormat, ModesMessage};

    use super::{decode, is_valid, rejected_line};
    use crate::store::Store;

    fn message(mb: [u8; 7]) -> ModesMessage {
        ModesMessage {
            mb,
            ..ModesMessage::default()
        }
    }

    #[test]
    fn valid_callsign_scores_56_and_is_stored() {
        // 0x20 then "EXS2MF  " (the harness README's example).
        let mut mm = message([0x20, 0x15, 0x84, 0xf2, 0x34, 0x68, 0x20]);
        assert_eq!(decode(&mut mm, Store::No), 56);
        assert!(!mm.callsign_valid);
        assert_eq!(decode(&mut mm, Store::Yes), 56);
        assert_eq!(mm.commb_format, CommBFormat::AircraftIdent);
        assert!(mm.callsign_valid);
        assert_eq!(&mm.callsign, b"EXS2MF  \0\0\0\0\0\0\0\0");
    }

    #[test]
    fn invalid_character_rejects_without_storing() {
        // The first character code 0x3f is '?', which is not in the valid set.
        let mut mm = message([0x20, 0xfc, 0, 0, 0, 0, 0]);
        assert_eq!(decode(&mut mm, Store::Yes), 0);
        assert_eq!(mm.commb_format, CommBFormat::Unknown);
        assert!(!mm.callsign_valid);
        assert_eq!(mm.callsign, [0; 16]);
    }

    #[test]
    fn wrong_identifier_rejects() {
        let mut mm = message([0x21, 0x15, 0x84, 0xf2, 0x34, 0x68, 0x20]);
        assert_eq!(decode(&mut mm, Store::No), 0);
    }

    #[test]
    fn valid_character_set_is_letters_dash_to_nine_space_and_at() {
        let valid: Vec<u8> = (0..=u8::MAX).filter(|&c| is_valid(c)).collect();
        let mut expected: Vec<u8> = (b'A'..=b'Z').chain(b'-'..=b'9').chain(*b" @").collect();
        expected.sort_unstable();
        assert_eq!(valid, expected);
    }

    #[test]
    fn rejected_line_matches_the_c_format() {
        assert_eq!(
            rejected_line(0x0a_bcde, *b"AB?DEFGH"),
            "0abcde AB?DEFGH (len: 8)"
        );
        assert_eq!(
            rejected_line(0x48_40d6, *b"AB?DEFGH"),
            "4840d6 AB?DEFGH (len: 8)"
        );
    }
}
