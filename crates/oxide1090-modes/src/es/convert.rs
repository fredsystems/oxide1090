// Copyright (C) 2026 Fred Clausen
// SPDX-License-Identifier: GPL-3.0-or-later
//
// Derived from readsb's mode_s.c (the implicit C numeric conversions of the extended squitter decoders), which carries:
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

//! The numeric conversions the extended squitter decoders share, each naming
//! the C conversion it stands for.
//!
//! Every value passed in is a bit-field of at most 13 bits (or a small
//! expression of them), so none of the failure cases of the underlying
//! `oxide1090-conv` conversions can occur; each helper maps its error to a
//! fixed fallback instead of panicking.

use oxide1090_conv::{ConvUtil, RoundToNearestEven};
use oxide1090_modes_message::Emergency;

/// A C `double` assigned to a `float`, or passed as a `float` argument:
/// narrowing to nearest-even.
///
/// Fails only for NaN or a finite value beyond `f32::MAX`; every call site
/// narrows a finite value of at most a few tens of millions, so the NaN
/// fallback is unreachable.
#[inline]
pub(super) fn narrow(value: f64) -> f32 {
    value
        .approx_as_by::<f32, RoundToNearestEven>()
        .unwrap_or(f32::NAN)
}

/// A C `unsigned` converted to `float` (nearest-even; exact below 2^24).
///
/// Fails only past `f32::MAX`, which a `u32` never reaches.
#[inline]
pub(super) fn float_from(value: u32) -> f32 {
    value
        .approx_as_by::<f32, RoundToNearestEven>()
        .unwrap_or(f32::NAN)
}

/// A C `int` converted to `float` (nearest-even; exact below 2^24 in
/// magnitude).
///
/// Fails only past `f32::MAX`, which an `i32` never reaches.
#[inline]
pub(super) fn int_to_float(value: i32) -> f32 {
    value
        .approx_as_by::<f32, RoundToNearestEven>()
        .unwrap_or(f32::NAN)
}

/// A C `unsigned` converted to `int`.
///
/// Every value is a bit-field of at most 10 bits, far below `i32::MAX`; the
/// saturating fallback is unreachable.
#[inline]
pub(super) fn int_from(value: u32) -> i32 {
    value.value_as::<i32>().unwrap_or(i32::MAX)
}

/// A C `int` converted to `unsigned`: two's-complement reinterpretation, as
/// C does for a negative value (`nav.mcp_altitude = alt`).
#[inline]
pub(super) const fn unsigned_from(value: i32) -> u32 {
    value.cast_unsigned()
}

/// A bit-field value stored into a C bitfield narrower than a byte
/// (`opstatus.version:3`, `opstatus.cc_tc:2`): the low byte, which holds the
/// whole field.
#[inline]
pub(super) const fn bitfield_byte(value: u32) -> u8 {
    let [_, _, _, low] = value.to_be_bytes();
    low
}

/// A bit-field value used as an index. Callers pass at most six bits.
#[inline]
pub(super) fn index(value: u32) -> usize {
    value.value_as::<usize>().unwrap_or(usize::MAX)
}

/// A 3-bit field cast to `emergency_t`; the enum has an enumerator for each
/// of the eight values.
pub(super) const fn emergency_from_bits(value: u32) -> Emergency {
    match value {
        0 => Emergency::None,
        1 => Emergency::General,
        2 => Emergency::Lifeguard,
        3 => Emergency::MinFuel,
        4 => Emergency::Nordo,
        5 => Emergency::Unlawful,
        6 => Emergency::Downed,
        _ => Emergency::Reserved,
    }
}

#[cfg(test)]
mod tests {
    use oxide1090_modes_message::Emergency;

    use super::{
        bitfield_byte, emergency_from_bits, float_from, index, int_from, int_to_float, narrow,
        unsigned_from,
    };

    #[test]
    fn narrow_rounds_to_nearest_even() {
        assert_eq!(narrow(0.1).to_bits(), 0.1_f32.to_bits());
        assert_eq!(narrow(1.0 / 3.0).to_bits(), (1.0_f32 / 3.0).to_bits());
        assert_eq!(narrow(-0.0).to_bits(), (-0.0_f32).to_bits());
        // 2^24 + 1 is a tie between 2^24 and 2^24 + 2: nearest-even takes 2^24.
        assert_eq!(narrow(16_777_217.0).to_bits(), 16_777_216.0_f32.to_bits());
        assert_eq!(narrow(16_777_219.0).to_bits(), 16_777_220.0_f32.to_bits());
    }

    #[test]
    fn small_integers_convert_exactly() {
        assert_eq!(float_from(511).to_bits(), 511.0_f32.to_bits());
        assert_eq!(int_to_float(-4092).to_bits(), (-4092.0_f32).to_bits());
        assert_eq!(int_from(1023), 1023);
        assert_eq!(index(63), 63);
    }

    #[test]
    fn a_negative_int_wraps_to_unsigned_as_in_c() {
        assert_eq!(unsigned_from(-1000), 0xffff_fc18);
        assert_eq!(unsigned_from(5), 5);
    }

    #[test]
    fn bitfields_keep_their_value() {
        assert_eq!(bitfield_byte(7), 7);
        assert_eq!(bitfield_byte(3), 3);
    }

    #[test]
    fn emergency_covers_every_three_bit_value() {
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
            assert_eq!(emergency_from_bits(bits), expected);
            assert_eq!(
                emergency_from_bits(bits).as_c(),
                i32::try_from(bits).unwrap()
            );
        }
    }
}
