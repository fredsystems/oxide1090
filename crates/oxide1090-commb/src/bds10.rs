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

//! BDS 1,0: data link capabilities.

use oxide1090_modes_message::{CommBFormat, ModesMessage};

use crate::field::bits;
use crate::store::Store;

/// `decodeBDS10`: 56 when the BDS identifier is 0x10 and the reserved bits
/// 10-14 are zero, otherwise 0.
pub(crate) fn decode(mm: &mut ModesMessage, storing: Store) -> i32 {
    // BDS identifier
    if mm.mb.first() != Some(&0x10) {
        return 0;
    }

    // Reserved bits
    if bits::<10, 14>(mm.mb) != 0 {
        return 0;
    }

    // Looks plausible.
    if storing.is_yes() {
        mm.commb_format = CommBFormat::DatalinkCaps;
    }

    56
}

#[cfg(test)]
mod tests {
    use oxide1090_modes_message::{CommBFormat, ModesMessage};

    use super::decode;
    use crate::store::Store;

    fn message(mb: [u8; 7]) -> ModesMessage {
        ModesMessage {
            mb,
            ..ModesMessage::default()
        }
    }

    #[test]
    fn identifier_and_clear_reserved_bits_score_56() {
        let mut mm = message([0x10, 0x00, 0, 0, 0, 0, 0]);
        assert_eq!(decode(&mut mm, Store::Yes), 56);
        assert_eq!(mm.commb_format, CommBFormat::DatalinkCaps);
    }

    #[test]
    fn wrong_identifier_or_reserved_bit_rejects() {
        assert_eq!(decode(&mut message([0x11, 0, 0, 0, 0, 0, 0]), Store::No), 0);
        // Bit 14 is the low bit of the second byte's first six bits.
        assert_eq!(
            decode(&mut message([0x10, 0x04, 0, 0, 0, 0, 0]), Store::No),
            0
        );
        // Bit 9 and bit 15 are not reserved.
        assert_eq!(
            decode(&mut message([0x10, 0x80, 0, 0, 0, 0, 0]), Store::No),
            56
        );
        assert_eq!(
            decode(&mut message([0x10, 0x01, 0, 0, 0, 0, 0]), Store::No),
            56
        );
    }
}
