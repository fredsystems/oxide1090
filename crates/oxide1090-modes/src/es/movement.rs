// Copyright (C) 2026 Fred Clausen
// SPDX-License-Identifier: GPL-3.0-or-later
//
// Derived from readsb's mode_s.c (`decodeMovementFieldV2` and `decodeMovementFieldV0`), which carries:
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

//! The 7-bit surface ground movement field, decoded to a ground speed.
//!
//! The field is a piecewise-linear, roughly exponential scale; each code is a
//! range of speeds and the result is the middle of the range. Both functions
//! do their arithmetic in `double` and narrow to `float` on return, as C does:
//! the unsigned `movement` is converted to `double` by the `+ 0.5`, and the
//! expressions are evaluated left to right.
//!
//! Movement codes 0, 125, 126 and 127 are all invalid, but the caller traps
//! for them before it calls these.

use super::convert::narrow;

/// Decodes the movement field for ADS-B version 2 (`decodeMovementFieldV2`).
#[expect(
    clippy::suboptimal_flops,
    clippy::manual_midpoint,
    reason = "mul_add would fuse the multiply and add into one rounding, and C (-std=c11, no contraction) rounds twice; the expressions are C's, ported literally, and must match it bit for bit"
)]
pub(super) fn decode_movement_field_v2(movement: u32) -> f32 {
    // Each movement value is a range of speeds;
    // we return the midpoint of the range (rounded to the nearest integer)
    if movement >= 125 {
        0.0 // invalid
    } else if movement == 124 {
        180.0 // gs > 175kt, pick a value..
    } else if movement >= 109 {
        narrow(100.0 + (f64::from(movement - 109) + 0.5) * 5.0) // 100 < gs <= 175 in 5kt steps
    } else if movement >= 94 {
        narrow(70.0 + (f64::from(movement - 94) + 0.5) * 2.0) // 70 < gs <= 100 in 2kt steps
    } else if movement >= 39 {
        narrow(15.0 + (f64::from(movement - 39) + 0.5) * 1.0) // 15 < gs <= 70 in 1kt steps
    } else if movement >= 13 {
        narrow(2.0 + (f64::from(movement - 13) + 0.5) * 0.50) // 2 < gs <= 15 in 0.5kt steps
    } else if movement >= 9 {
        narrow(1.0 + (f64::from(movement - 9) + 0.5) * 0.25) // 1 < gs <= 2 in 0.25kt steps
    } else if movement >= 3 {
        // 0.125 < gs <= 1 in 0.875/6 kt step
        narrow(0.125 + (f64::from(movement - 3) + 0.5) * 0.875 / 6.0)
    } else if movement >= 2 {
        narrow(0.125 / 2.0) // 0 < gs <= 0.125
    } else {
        // 1: stopped, gs = 0
        // 0: no data
        0.0
    }
}

/// Decodes the movement field for ADS-B version 0 (`decodeMovementFieldV0`).
#[expect(
    clippy::suboptimal_flops,
    clippy::manual_midpoint,
    reason = "mul_add would fuse the multiply and add into one rounding, and C (-std=c11, no contraction) rounds twice; the expressions are C's, ported literally, and must match it bit for bit"
)]
pub(super) fn decode_movement_field_v0(movement: u32) -> f32 {
    // Each movement value is a range of speeds;
    // we return the midpoint of the range
    if movement >= 125 {
        0.0 // invalid
    } else if movement == 124 {
        180.0 // gs >= 175kt, pick a value..
    } else if movement >= 109 {
        narrow(100.0 + (f64::from(movement - 109) + 0.5) * 5.0) // 100 < gs <= 175 in 5kt steps
    } else if movement >= 94 {
        narrow(70.0 + (f64::from(movement - 94) + 0.5) * 2.0) // 70 < gs <= 100 in 2kt steps
    } else if movement >= 39 {
        narrow(15.0 + (f64::from(movement - 39) + 0.5) * 1.0) // 15 < gs <= 70 in 1kt steps
    } else if movement >= 13 {
        narrow(2.0 + (f64::from(movement - 13) + 0.5) * 0.50) // 2 < gs <= 15 in 0.5kt steps
    } else if movement >= 9 {
        narrow(1.0 + (f64::from(movement - 9) + 0.5) * 0.25) // 1 < gs <= 2 in 0.25kt steps
    } else if movement >= 2 {
        // 0.125 < gs <= 1 in 0.125kt step
        narrow(0.125 + (f64::from(movement - 2) + 0.5) * 0.125)
    } else {
        // 1: stopped, gs < 0.125kt
        // 0: no data
        0.0
    }
}

#[cfg(test)]
mod tests {
    use super::{decode_movement_field_v0, decode_movement_field_v2};
    use crate::es::convert::narrow;

    #[test]
    fn invalid_and_boundary_codes() {
        for decode in [decode_movement_field_v0, decode_movement_field_v2] {
            for movement in [0, 1, 125, 126, 127] {
                assert_eq!(decode(movement).to_bits(), 0.0_f32.to_bits(), "{movement}");
            }
            assert_eq!(decode(124).to_bits(), 180.0_f32.to_bits());
        }
    }

    #[test]
    fn the_tier_midpoints() {
        // (movement, speed) for both versions
        for (movement, speed) in [
            (109, 102.5),
            (123, 172.5),
            (94, 71.0),
            (108, 99.0),
            (39, 15.5),
            (93, 69.5),
            (13, 2.25),
            (38, 14.75),
            (9, 1.125),
            (12, 1.875),
        ] {
            assert_eq!(decode_movement_field_v0(movement), speed, "v0 {movement}");
            assert_eq!(decode_movement_field_v2(movement), speed, "v2 {movement}");
        }
    }

    #[test]
    fn the_slowest_codes_differ_between_versions() {
        // v2: 2 is "0 < gs <= 0.125"; 3 to 8 are steps of 0.875/6.
        assert_eq!(decode_movement_field_v2(2), 0.0625);
        assert_eq!(
            decode_movement_field_v2(3).to_bits(),
            narrow(0.125 + 0.5 * 0.875 / 6.0).to_bits()
        );
        // v0: 2 to 8 are steps of 0.125.
        assert_eq!(decode_movement_field_v0(2), 0.1875);
        assert_eq!(decode_movement_field_v0(8), 0.9375);
    }
}
