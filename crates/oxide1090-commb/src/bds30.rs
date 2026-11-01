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

//! BDS 3,0: ACAS resolution advisory.

use oxide1090_modes_message::{CommBFormat, ModesMessage};

use crate::store::Store;

/// `decodeBDS30`: 56 when the BDS identifier is 0x30 ("just accept it"),
/// otherwise 0. Storing marks the ACAS RA valid.
pub(crate) fn decode(mm: &mut ModesMessage, storing: Store) -> i32 {
    // BDS identifier
    if mm.mb.first() != Some(&0x30) {
        return 0;
    }

    if storing.is_yes() {
        mm.commb_format = CommBFormat::AcasRa;
        mm.acas_ra_valid = true;
    }

    // just accept it.
    56
}

#[cfg(test)]
mod tests {
    use oxide1090_modes_message::{CommBFormat, ModesMessage};

    use super::decode;
    use crate::store::Store;

    #[test]
    fn identifier_alone_scores_56_and_marks_the_ra_valid() {
        let mut mm = ModesMessage {
            mb: [0x30, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff],
            ..ModesMessage::default()
        };
        assert_eq!(decode(&mut mm, Store::No), 56);
        assert!(!mm.acas_ra_valid);
        assert_eq!(decode(&mut mm, Store::Yes), 56);
        assert!(mm.acas_ra_valid);
        assert_eq!(mm.commb_format, CommBFormat::AcasRa);
    }

    #[test]
    fn other_identifiers_reject() {
        let mut mm = ModesMessage {
            mb: [0x31, 0, 0, 0, 0, 0, 0],
            ..ModesMessage::default()
        };
        assert_eq!(decode(&mut mm, Store::Yes), 0);
        assert!(!mm.acas_ra_valid);
    }
}
