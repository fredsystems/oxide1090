// Copyright (C) 2026 Fred Clausen
// SPDX-License-Identifier: GPL-3.0-or-later
//
// Derived from readsb's mode_ac.c (`decodeModeAMessage`), which carries:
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

//! The decoded message of a Mode A/C reply.

use oxide1090_modeac::{INVALID_ALTITUDE, mode_a_to_mode_c, squawk_hex_to_dec};
use oxide1090_modes_message::{AddrType, AltitudeUnit, DataSource, ModesMessage};

use crate::es::NON_ICAO_ADDRESS;

/// `DFTYPE_MODEAC` (readsb.h:153): Valid Mode S downlink formats are DF0 to
/// DF31, so 77 marks Mode A/C.
const DFTYPE_MODEAC: i32 = 77;

/// Fills in `mm` from the 16-bit Mode A reply `mode_a` (`decodeModeAMessage`).
///
/// The message becomes a Mode S style one: two bytes of `msg` and `verbatim`,
/// `msgbits` 16, a non-ICAO address fudged from the squawk with the ident bit
/// removed, the squawk, the ident as the SPI flag, and, when the reply is not
/// an ident and is a valid Mode C code, the altitude. The caller supplies a
/// zeroed message, as the input path does; nothing else is touched.
pub fn decode_mode_a_message(mm: &mut ModesMessage, mode_a: u32) {
    mm.source = DataSource::ModeAc;
    mm.addrtype = AddrType::ModeA;
    mm.msgtype = DFTYPE_MODEAC; // Valid Mode S DF's are DF-00 to DF-31.
    // so use DFTYPE_MODEAC (77) to indicate Mode A/C

    mm.msgbits = 16; // Fudge up a Mode S style data stream
    let [_, _, high, low] = mode_a.to_be_bytes();
    let [msg0, msg1, ..] = &mut mm.msg;
    *msg0 = high;
    *msg1 = low;
    let [verbatim0, verbatim1, ..] = &mut mm.verbatim;
    *verbatim0 = high;
    *verbatim1 = low;

    // Fudge an address based on Mode A (remove the Ident bit)
    mm.addr = (mode_a & 0x0000_FF7F) | NON_ICAO_ADDRESS;

    // Set the Identity field to ModeA
    mm.squawk_hex = mode_a & 0x7777;
    mm.squawk_dec = squawk_hex_to_dec(mm.squawk_hex);
    mm.squawk_valid = true;

    // Flag ident in flight status
    mm.spi = mode_a & 0x0080 != 0;
    mm.spi_valid = true;

    // Decode an altitude if this looks like a possible mode C
    if !mm.spi {
        let mode_c = mode_a_to_mode_c(mode_a);
        if mode_c != INVALID_ALTITUDE {
            mm.baro_alt = mode_c * 100;
            mm.baro_alt_unit = AltitudeUnit::Feet;
            mm.baro_alt_valid = true;
        }
    }

    // Not much else we can tell from a Mode A/C reply.
    // Just fudge up a few bits to keep other code happy
    mm.correctedbits = 0;
}

#[cfg(test)]
mod tests {
    use oxide1090_modes_message::{AddrType, AltitudeUnit, DataSource, ModesMessage};

    use super::decode_mode_a_message;

    fn decode(mode_a: u32) -> ModesMessage {
        let mut mm = ModesMessage::default();
        decode_mode_a_message(&mut mm, mode_a);
        mm
    }

    #[test]
    fn a_plain_squawk_has_a_mode_c_altitude() {
        // 0x0010 (C1) is a valid Mode C code.
        let mm = decode(0x0010);
        assert_eq!(mm.source, DataSource::ModeAc);
        assert_eq!(mm.addrtype, AddrType::ModeA);
        assert_eq!(mm.msgtype, 77);
        assert_eq!(mm.msgbits, 16);
        assert_eq!(&mm.msg[..3], &[0x00, 0x10, 0x00]);
        assert_eq!(&mm.verbatim[..3], &[0x00, 0x10, 0x00]);
        assert_eq!(mm.addr, 0x0100_0010);
        assert_eq!(mm.squawk_hex, 0x0010);
        assert_eq!(mm.squawk_dec, 10);
        assert!(mm.squawk_valid);
        assert!(mm.spi_valid);
        assert!(!mm.spi);
        assert!(mm.baro_alt_valid);
        assert_eq!(mm.baro_alt_unit, AltitudeUnit::Feet);
        assert_eq!(mm.correctedbits, 0);
    }

    #[test]
    fn the_ident_bit_is_the_spi_flag_and_not_part_of_the_address() {
        let mm = decode(0x1280);
        assert!(mm.spi);
        assert!(mm.spi_valid);
        assert_eq!(mm.addr, 0x0100_1200);
        assert_eq!(mm.squawk_hex, 0x1200);
        assert_eq!(mm.squawk_dec, 1200);
        // No altitude for an ident.
        assert!(!mm.baro_alt_valid);
        assert_eq!(mm.baro_alt, 0);
        assert_eq!(&mm.msg[..2], &[0x12, 0x80]);
    }

    #[test]
    fn a_code_that_is_not_mode_c_has_no_altitude() {
        // 0x0001 (D1 without anything else) is not a valid Mode C code.
        let mm = decode(0x0001);
        assert!(!mm.baro_alt_valid);
        assert_eq!(mm.baro_alt_unit, AltitudeUnit::default());
        assert!(mm.squawk_valid);
    }

    #[test]
    fn bits_outside_the_squawk_are_kept_in_the_frame_but_not_the_squawk() {
        let mm = decode(0xffff);
        assert_eq!(&mm.msg[..2], &[0xff, 0xff]);
        assert_eq!(mm.squawk_hex, 0x7777);
        assert_eq!(mm.addr, 0x0100_ff7f);
        assert!(mm.spi);
    }

    #[test]
    fn only_the_documented_fields_change() {
        let mut expected = ModesMessage {
            source: DataSource::ModeAc,
            addrtype: AddrType::ModeA,
            msgtype: 77,
            msgbits: 16,
            addr: 0x0100_0777,
            squawk_hex: 0x0777,
            squawk_dec: 777,
            squawk_valid: true,
            spi_valid: true,
            ..ModesMessage::default()
        };
        expected.msg[..2].copy_from_slice(&[0x07, 0x77]);
        expected.verbatim[..2].copy_from_slice(&[0x07, 0x77]);
        let mm = decode(0x0777);
        // 0x0777 is not a valid Mode C code either.
        assert_eq!(mm, expected);
    }
}
