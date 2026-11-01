// Copyright (C) 2026 Fred Clausen
// SPDX-License-Identifier: GPL-3.0-or-later
//
// Derived from readsb's mode_s.c (the `getbits(me, ...)` and `getbit(me, ...)` calls of the extended squitter decoders), which carries:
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

//! Accessors for the 56-bit ME field of an extended squitter, numbered as
//! C's `getbits(me, first, last)` numbers them: bit 1 is the most significant
//! bit of the first ME byte.
//!
//! The bit range is a const generic, so a range outside the ME field is a
//! compile error, not a runtime failure.

use oxide1090_bits::{getbit, getbits};

/// The ME field of a DF17 or DF18 frame (`mm->ME`).
pub(super) type Me = [u8; 7];

/// Bits `FIRST..=LAST` of ME, right-aligned (`getbits(me, FIRST, LAST)`).
pub(super) fn bits<const FIRST: u32, const LAST: u32>(me: Me) -> u32 {
    getbits::<FIRST, LAST, 7>(&me)
}

/// Whether bit `N` of ME is set (`getbit(me, N)` used as a truth value).
pub(super) fn flag<const N: u32>(me: Me) -> bool {
    getbit::<N, 7>(&me) != 0
}

/// An ME field with each `(first, last, value)` range of bits set, in C's
/// bit numbering, for the unit tests of the decoders.
#[cfg(test)]
pub(super) fn build(fields: &[(u32, u32, u64)]) -> Me {
    let mut value = 0_u64;
    for &(first, last, field) in fields {
        assert!(
            field < 1 << (last - first + 1),
            "{field} in bits {first}-{last}"
        );
        value |= field << (56 - last);
    }
    let [_, me @ ..] = value.to_be_bytes();
    me
}

#[cfg(test)]
mod tests {
    use super::{bits, build, flag};

    #[test]
    fn build_places_each_range_by_c_bit_number() {
        assert_eq!(build(&[(1, 5, 31)]), [0xf8, 0, 0, 0, 0, 0, 0]);
        assert_eq!(build(&[(56, 56, 1)]), [0, 0, 0, 0, 0, 0, 1]);
        assert_eq!(
            build(&[(1, 5, 29), (6, 7, 1), (9, 20, 0xabc)]),
            [0xea, 0xab, 0xc0, 0, 0, 0, 0]
        );
    }

    #[test]
    fn bits_are_numbered_from_the_most_significant_bit() {
        let me = [0b1010_0000, 0, 0, 0, 0, 0, 0b0000_0001];
        assert_eq!(bits::<1, 3>(me), 0b101);
        assert_eq!(bits::<1, 8>(me), 0xa0);
        assert_eq!(bits::<49, 56>(me), 1);
        assert!(flag::<1>(me));
        assert!(!flag::<2>(me));
        assert!(flag::<3>(me));
        assert!(flag::<56>(me));
        assert!(!flag::<55>(me));
    }
}
