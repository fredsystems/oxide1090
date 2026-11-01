// Copyright (C) 2026 Fred Clausen
// SPDX-License-Identifier: GPL-3.0-or-later
//
// Derived from readsb's mode_s.c (`decodeID13Field`, `decodeAC13Field`,
// `decodeAC12Field`, `setSquawkFromID13`), which carries:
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

//! The identity and altitude field decoders: the 13-bit Gillham identity, the
//! 13-bit altitude code of DF0/4/16/20, and the 12-bit altitude code of the
//! extended squitter.

use oxide1090_modeac::{INVALID_ALTITUDE, mode_a_to_mode_c, squawk_hex_to_dec};
use oxide1090_modes_message::{AltitudeUnit, ModesMessage};

/// An altitude field decoded by [`decode_ac13_field`] or [`decode_ac12_field`].
///
/// C returns the altitude and writes the unit and Q bit through pointers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct DecodedAltitude {
    /// The altitude in `unit`, or [`INVALID_ALTITUDE`].
    pub(crate) altitude: i32,
    /// The unit, set whether or not the altitude is valid.
    pub(crate) unit: AltitudeUnit,
    /// Whether the field's Q bit is set (C's `*mm_q_bit = 1`), valid altitude
    /// or not.
    pub(crate) q_bit: bool,
}

/// The low 16 bits of a raw field as a C `int`.
///
/// C passes the (at most 13-bit) fields as `int`. This is that conversion
/// without a failure case: the value is masked to 16 bits first.
const fn field_as_int(field: u32) -> i32 {
    let [_, _, high, low] = field.to_be_bytes();
    i32::from_be_bytes([0, 0, high, low])
}

/// Decodes the 13-bit identity field into a hex number whose four hex digits
/// are the four octal squawk digits (`decodeID13Field`).
///
/// Message bits 20 to 32 are interleaved as
/// `C1-A1-C2-A2-C4-A4-ZERO-B1-D1-B2-D2-B4-D4`. Every group of three bits `A`,
/// `B`, `C`, `D` is an integer from 0 to 7. C returns an `int` that is never
/// negative (at most `0x7777`); it is a `u32` here, as its callers use it.
///
/// For more information see <http://en.wikipedia.org/wiki/Gillham_code>.
pub(crate) const fn decode_id13_field(id13_field: u32) -> u32 {
    let mut hex_gillham = 0;

    if id13_field & 0x1000 != 0 {
        hex_gillham |= 0x0010; // Bit 12 = C1
    }
    if id13_field & 0x0800 != 0 {
        hex_gillham |= 0x1000; // Bit 11 = A1
    }
    if id13_field & 0x0400 != 0 {
        hex_gillham |= 0x0020; // Bit 10 = C2
    }
    if id13_field & 0x0200 != 0 {
        hex_gillham |= 0x2000; // Bit  9 = A2
    }
    if id13_field & 0x0100 != 0 {
        hex_gillham |= 0x0040; // Bit  8 = C4
    }
    if id13_field & 0x0080 != 0 {
        hex_gillham |= 0x4000; // Bit  7 = A4
    }
    // Bit 6 = X or M is not part of the squawk.
    if id13_field & 0x0020 != 0 {
        hex_gillham |= 0x0100; // Bit  5 = B1
    }
    if id13_field & 0x0010 != 0 {
        hex_gillham |= 0x0001; // Bit  4 = D1 or Q
    }
    if id13_field & 0x0008 != 0 {
        hex_gillham |= 0x0200; // Bit  3 = B2
    }
    if id13_field & 0x0004 != 0 {
        hex_gillham |= 0x0002; // Bit  2 = D2
    }
    if id13_field & 0x0002 != 0 {
        hex_gillham |= 0x0400; // Bit  1 = B4
    }
    if id13_field & 0x0001 != 0 {
        hex_gillham |= 0x0004; // Bit  0 = D4
    }

    hex_gillham
}

/// Decodes the 13-bit AC altitude field of DF0, 4, 16, 20 and others
/// (`decodeAC13Field`).
///
/// The unit is [`AltitudeUnit::Feet`], or [`AltitudeUnit::Meters`] when the M
/// bit is set; the altitude in meters is not implemented in C and is always
/// [`INVALID_ALTITUDE`].
pub(crate) fn decode_ac13_field(ac13_field: u32) -> DecodedAltitude {
    let m_bit = ac13_field & 0x0040 != 0; // set = meters, clear = feet
    let q_bit = ac13_field & 0x0010 != 0; // set = 25 ft encoding, clear = Gillham Mode C encoding

    if m_bit {
        // C leaves the altitude for the meter unit unimplemented.
        return DecodedAltitude {
            altitude: INVALID_ALTITUDE,
            unit: AltitudeUnit::Meters,
            q_bit,
        };
    }

    let altitude = if q_bit {
        // N is the 11 bit integer resulting from the removal of bit Q and M
        let n = field_as_int(
            ((ac13_field & 0x1F80) >> 2) | ((ac13_field & 0x0020) >> 1) | (ac13_field & 0x000F),
        );
        // The final altitude is resulting number multiplied by 25, minus 1000.
        (n * 25) - 1000
    } else {
        // N is an 11 bit Gillham coded altitude
        gillham_altitude(ac13_field)
    };

    DecodedAltitude {
        altitude,
        unit: AltitudeUnit::Feet,
        q_bit,
    }
}

/// Decodes the 12-bit AC altitude field of DF17 and others
/// (`decodeAC12Field`); the unit is always [`AltitudeUnit::Feet`].
#[cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "first used by the extended squitter decoder in Task 03.9"
    )
)]
pub(crate) fn decode_ac12_field(ac12_field: u32) -> DecodedAltitude {
    let q_bit = ac12_field & 0x10 != 0; // Bit 48 = Q

    let altitude = if q_bit {
        // N is the 11 bit integer resulting from the removal of bit Q at bit 4
        let n = field_as_int(((ac12_field & 0x0FE0) >> 1) | (ac12_field & 0x000F));
        // The final altitude is the resulting number multiplied by 25, minus 1000.
        (n * 25) - 1000
    } else {
        // Make N a 13 bit Gillham coded altitude by inserting M=0 at bit 6
        gillham_altitude(((ac12_field & 0x0FC0) << 1) | (ac12_field & 0x003F))
    };

    DecodedAltitude {
        altitude,
        unit: AltitudeUnit::Feet,
        q_bit,
    }
}

/// The altitude of a 13-bit Gillham coded field, or [`INVALID_ALTITUDE`]
/// when it is invalid or below -1200 feet.
fn gillham_altitude(field13: u32) -> i32 {
    let n = mode_a_to_mode_c(decode_id13_field(field13));
    if n < -12 {
        return INVALID_ALTITUDE;
    }

    100 * n
}

/// Sets the squawk fields from a 13-bit identity field (`setSquawkFromID13`).
pub(crate) const fn set_squawk_from_id13(mm: &mut ModesMessage, id13_field: u32) {
    mm.squawk_hex = decode_id13_field(id13_field);
    mm.squawk_dec = squawk_hex_to_dec(mm.squawk_hex);
    mm.squawk_valid = true;
}

#[cfg(test)]
mod tests {
    use oxide1090_modeac::INVALID_ALTITUDE;
    use oxide1090_modes_message::{AltitudeUnit, ModesMessage};

    use super::{
        DecodedAltitude, decode_ac12_field, decode_ac13_field, decode_id13_field,
        set_squawk_from_id13,
    };

    fn feet(altitude: i32, q_bit: bool) -> DecodedAltitude {
        DecodedAltitude {
            altitude,
            unit: AltitudeUnit::Feet,
            q_bit,
        }
    }

    #[test]
    fn id13_maps_each_bit_to_its_squawk_bit() {
        // (ID13 mask, hex Gillham mask), from the comments in mode_s.c
        let bits = [
            (0x1000, 0x0010), // C1
            (0x0800, 0x1000), // A1
            (0x0400, 0x0020), // C2
            (0x0200, 0x2000), // A2
            (0x0100, 0x0040), // C4
            (0x0080, 0x4000), // A4
            (0x0020, 0x0100), // B1
            (0x0010, 0x0001), // D1 or Q
            (0x0008, 0x0200), // B2
            (0x0004, 0x0002), // D2
            (0x0002, 0x0400), // B4
            (0x0001, 0x0004), // D4
        ];
        for (id13, hex) in bits {
            assert_eq!(decode_id13_field(id13), hex, "ID13 bit {id13:#06x}");
        }
        assert_eq!(decode_id13_field(0), 0);
        // Bit 6 (X or M) is not part of the squawk.
        assert_eq!(decode_id13_field(0x0040), 0);
        assert_eq!(decode_id13_field(0x1fbf), 0x7777);
        assert_eq!(decode_id13_field(0xffff_e000), 0);
    }

    #[test]
    fn ac13_25_foot_encoding() {
        // Vectors from decode_dump on DF4 frames carrying these AC values.
        assert_eq!(decode_ac13_field(0x0010), feet(-1000, true));
        assert_eq!(decode_ac13_field(0x0011), feet(-975, true));
        assert_eq!(decode_ac13_field(0x0190), feet(1400, true));
        assert_eq!(decode_ac13_field(0x0130), feet(1000, true));
        assert_eq!(decode_ac13_field(0x0410), feet(5400, true));
        assert_eq!(decode_ac13_field(0x1090), feet(25400, true));
        assert_eq!(decode_ac13_field(0x1fbf), feet(50175, true));
    }

    #[test]
    fn ac13_gillham_encoding() {
        assert_eq!(decode_ac13_field(0x0100), feet(-1200, false));
        assert_eq!(decode_ac13_field(0x0400), feet(-1000, false));
        assert_eq!(decode_ac13_field(0x1000), feet(-800, false));
        // Not a valid Mode C code: the unit is still feet and Q is clear.
        for ac13 in [0x0004, 0x0020, 0x0080, 0x0200, 0x0800, 0x11a0] {
            assert_eq!(
                decode_ac13_field(ac13),
                feet(INVALID_ALTITUDE, false),
                "AC {ac13:#06x}"
            );
        }
    }

    #[test]
    fn ac13_meters_are_never_decoded() {
        for (ac13, q_bit) in [(0x0040, false), (0x0050, true), (0x1fff, true)] {
            assert_eq!(
                decode_ac13_field(ac13),
                DecodedAltitude {
                    altitude: INVALID_ALTITUDE,
                    unit: AltitudeUnit::Meters,
                    q_bit,
                }
            );
        }
    }

    #[test]
    fn ac12_25_foot_encoding() {
        assert_eq!(decode_ac12_field(0x010), feet(-1000, true));
        assert_eq!(decode_ac12_field(0x011), feet(-975, true));
        assert_eq!(decode_ac12_field(0xff0 | 0xf), feet(50175, true));
        // 38000 ft: n = (38000 + 1000) / 25 = 1560 = 0b110_0001_1000.
        assert_eq!(decode_ac12_field(0xc38), feet(38000, true));
    }

    #[test]
    fn ac12_gillham_encoding() {
        assert_eq!(decode_ac12_field(0x080), feet(-1200, false));
        assert_eq!(decode_ac12_field(0x200), feet(-1000, false));
        assert_eq!(decode_ac12_field(0x800), feet(-800, false));
        assert_eq!(decode_ac12_field(0x400), feet(INVALID_ALTITUDE, false));
    }

    #[test]
    fn ac12_gillham_is_ac13_with_the_m_bit_inserted() {
        for ac12 in (0..0x1000_u32).filter(|ac12| ac12 & 0x10 == 0) {
            let ac13 = ((ac12 & 0x0fc0) << 1) | (ac12 & 0x003f);
            assert_eq!(decode_ac12_field(ac12), decode_ac13_field(ac13));
        }
    }

    #[test]
    fn squawk_is_set_from_the_identity_field() {
        let mut mm = ModesMessage::default();
        // A1 and C1: hex 0x1010, decimal 1010.
        set_squawk_from_id13(&mut mm, 0x1800);
        assert_eq!(mm.squawk_hex, 0x1010);
        assert_eq!(mm.squawk_dec, 1010);
        assert!(mm.squawk_valid);
    }
}
