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

//! The empty response: an all-zero `MB`.

use oxide1090_modes_message::{CommBFormat, ModesMessage};

use crate::store::Store;

/// `decodeEmptyResponse`: 56 when every `MB` byte is zero, otherwise 0.
pub(crate) fn decode(mm: &mut ModesMessage, storing: Store) -> i32 {
    if mm.mb.iter().any(|&byte| byte != 0) {
        return 0;
    }

    if storing.is_yes() {
        mm.commb_format = CommBFormat::EmptyResponse;
    }

    56
}

#[cfg(test)]
mod tests {
    use oxide1090_modes_message::{CommBFormat, ModesMessage};

    use super::decode;
    use crate::store::Store;

    #[test]
    fn all_zero_payload_scores_56_and_stores_the_format() {
        let mut mm = ModesMessage::default();
        assert_eq!(decode(&mut mm, Store::No), 56);
        assert_eq!(mm.commb_format, CommBFormat::Unknown);
        assert_eq!(decode(&mut mm, Store::Yes), 56);
        assert_eq!(mm.commb_format, CommBFormat::EmptyResponse);
    }

    #[test]
    fn any_nonzero_byte_rejects() {
        for position in 0..7 {
            let mut mm = ModesMessage::default();
            mm.mb[position] = 1;
            assert_eq!(decode(&mut mm, Store::Yes), 0, "byte {position}");
            assert_eq!(mm.commb_format, CommBFormat::Unknown);
        }
    }
}
