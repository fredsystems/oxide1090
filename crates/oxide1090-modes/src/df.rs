// Copyright (C) 2026 Fred Clausen
// SPDX-License-Identifier: GPL-3.0-or-later
//
// Derived from readsb's mode_s.c (`fixDF17msgtype`, and the field decoding of
// `decodeModesMessage`), which carries:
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

//! The downlink-format helpers shared by scoring and decode, and the decoding
//! of each downlink format's fields.

use oxide1090_bits::{getbit, getbits, mb_field, me_field, modes_message_len_by_type};
use oxide1090_commb::decode_comm_b;
use oxide1090_crc::{CrcTables, ErrorCorrection, MessageBits, modes_checksum};
use oxide1090_modeac::INVALID_ALTITUDE;
use oxide1090_modes_message::{AirGround, DecodeResult, ModesMessage};

use crate::config::FixDf;
use crate::fields::{decode_ac13_field, set_squawk_from_id13};

/// The downlink format of a frame: its first five bits (`getbits(msg, 1, 5)`).
pub(crate) const fn downlink_format(msg: &[u8; 14]) -> u8 {
    let [first, ..] = msg;
    *first >> 3
}

/// The length class of a downlink format (`modesMessageLenByType`).
pub(crate) fn message_bits(df: u8) -> MessageBits {
    match modes_message_len_by_type(u32::from(df)) {
        112 => MessageBits::Long,
        _ => MessageBits::Short,
    }
}

/// `msgbits` as the C `int` stored in the message.
pub(crate) const fn message_bits_as_int(bits: MessageBits) -> i32 {
    match bits {
        MessageBits::Short => 56,
        MessageBits::Long => 112,
    }
}

/// Repairs a one-bit error in the downlink format of a would-be DF17
/// (`fixDF17msgtype`).
///
/// If `df` is one of the five values a single bit error turns DF17 into, and
/// forcing the first five bits to 17 gives a frame whose CRC is zero, the
/// frame is changed in place, `df` becomes 17, and the original first byte is
/// returned. Otherwise nothing changes and the result is `None`. Repair needs
/// both [`FixDf::Enabled`] and error correction on.
pub(crate) fn fix_df17_msgtype(
    msg: &mut [u8; 14],
    df: &mut u8,
    fix_df: FixDf,
    crc: &CrcTables,
) -> Option<u8> {
    if fix_df == FixDf::Disabled || crc.correction() == ErrorCorrection::Off {
        return None;
    }

    // Possible values for the downlink format with a single bit error of DF17.
    if !matches!(*df, 1 | 25 | 21 | 19 | 16) {
        return None;
    }

    let [first, ..] = msg;
    let orig_byte = *first;
    *first &= 7; // keep the last 3 bits, set the first 5 bits to 0
    *first |= 17 << 3; // set the first 5 bits to a value of 17

    if modes_checksum(msg, MessageBits::Long) == 0 {
        *df = 17;
        return Some(orig_byte);
    }

    let [first, ..] = msg;
    *first = orig_byte;
    None
}

/// Decodes the bulk of a frame whose CRC has been dealt with: every field
/// the downlink format carries, in `decodeModesMessage`'s order.
///
/// Reads `msg`, `msgtype`, `decode_result`, and the fields the CRC stage
/// set (`addr`, `maybe_addr`, `iid`, `correctedbits`).
pub(crate) fn decode_fields(mm: &mut ModesMessage) {
    let df = mm.msgtype;

    // AA (Address announced)
    if matches!(df, 11 | 17 | 18) {
        mm.aa = getbits::<9, 32, 14>(&mm.msg);
        mm.maybe_addr = mm.aa;
        if mm.decode_result == DecodeResult::Accepted {
            mm.addr = mm.aa;
        }
    }

    // AC (Altitude Code)
    if matches!(df, 0 | 4 | 16 | 20) {
        mm.ac = getbits::<20, 32, 14>(&mm.msg);
        if mm.ac != 0 {
            // Only attempt to decode if a valid (non zero) altitude is present
            let altitude = decode_ac13_field(mm.ac);
            mm.baro_alt = altitude.altitude;
            mm.baro_alt_unit = altitude.unit;
            if mm.baro_alt != INVALID_ALTITUDE {
                mm.alt_q_bit = altitude.q_bit;
                mm.baro_alt_valid = true;
            }
        }
    }

    // AF (DF19 Application Field) not decoded

    // CA (Capability)
    if matches!(df, 11 | 17) {
        mm.ca = getbits::<6, 8, 14>(&mm.msg);

        match mm.ca {
            0 | 6 | 7 => mm.airground = AirGround::Uncertain,
            4 => mm.airground = AirGround::Ground,
            5 => mm.airground = AirGround::Airborne,
            _ => {}
        }
    }

    // CC (Cross-link capability)
    if df == 0 {
        mm.cc = u32::from(getbit::<7, 14>(&mm.msg));
    }

    // CF (Control field)
    if df == 18 {
        mm.cf = getbits::<6, 8, 14>(&mm.msg);
    }

    // DR (Downlink Request)
    if matches!(df, 4 | 5 | 20 | 21) {
        mm.dr = getbits::<9, 13, 14>(&mm.msg);
    }

    // FS (Flight Status)
    if matches!(df, 4 | 5 | 20 | 21) {
        decode_flight_status(mm);
    }

    // ID (Identity)
    if matches!(df, 5 | 21) {
        // Gillham encoded Squawk
        mm.id = getbits::<20, 32, 14>(&mm.msg);
        if mm.id != 0 {
            set_squawk_from_id13(mm, mm.id);
        }
    }

    // KE (Control, ELM)
    if (24..=31).contains(&df) {
        mm.ke = u32::from(getbit::<4, 14>(&mm.msg));
    }

    // MB (message, Comm-B)
    if matches!(df, 20 | 21) {
        mm.mb = *mb_field(&mm.msg);
        decode_comm_b(mm);
    }

    // MD (message, Comm-D)
    if (24..=31).contains(&df) {
        let [_, md @ .., _, _, _] = &mm.msg;
        mm.md = *md;
    }

    // ME (message, extended squitter)
    if matches!(df, 17 | 18) {
        mm.me = *me_field(&mm.msg);
        decode_extended_squitter(mm);
    }

    // MV (message, ACAS)
    if df == 16 {
        mm.mv = *me_field(&mm.msg);
        if mm.mv.first() == Some(&0x30) {
            mm.acas_ra_valid = true;
        }
    }

    // ND (number of D-segment, Comm-D)
    if (24..=31).contains(&df) {
        mm.nd = getbits::<5, 8, 14>(&mm.msg);
    }

    // RI (Reply information, ACAS)
    if matches!(df, 0 | 16) {
        mm.ri = getbits::<14, 17, 14>(&mm.msg);
    }

    // SL (Sensitivity level, ACAS)
    if matches!(df, 0 | 16) {
        mm.sl = getbits::<9, 11, 14>(&mm.msg);
    }

    // UM (Utility Message)
    if matches!(df, 4 | 5 | 20 | 21) {
        mm.um = getbits::<14, 19, 14>(&mm.msg);
    }

    // VS (Vertical Status)
    if matches!(df, 0 | 16) {
        mm.vs = u32::from(getbit::<6, 14>(&mm.msg));
        mm.airground = if mm.vs != 0 {
            AirGround::Ground
        } else {
            AirGround::Uncertain
        };
    }
}

/// FS (Flight Status) of DF4, 5, 20 and 21: the field itself, then the alert,
/// SPI, and air/ground state it implies.
fn decode_flight_status(mm: &mut ModesMessage) {
    mm.fs = getbits::<6, 8, 14>(&mm.msg);
    mm.alert_valid = true;
    mm.spi_valid = true;

    match mm.fs {
        0 => mm.airground = AirGround::Uncertain,
        1 => mm.airground = AirGround::Ground,
        2 => {
            mm.airground = AirGround::Uncertain;
            mm.alert = true;
        }
        3 => {
            mm.airground = AirGround::Ground;
            mm.alert = true;
        }
        4 => {
            mm.airground = AirGround::Uncertain;
            mm.alert = true;
            mm.spi = true;
        }
        5 => {
            mm.airground = AirGround::Uncertain;
            mm.spi = true;
        }
        _ => {
            mm.spi_valid = false;
            mm.alert_valid = false;
        }
    }
}

/// The start of `decodeExtendedSquitter`: the ME type code.
///
/// Placeholder until Task 03.9, which ports the rest: the DF18 control-field
/// handling (address type, source, and the IMF bit) and the type-code
/// sub-decoders, several of which also set `mesub`. Until then a DF17 or DF18
/// carries only `metype`, and a DF18's address type stays as the CRC stage
/// left it.
fn decode_extended_squitter(mm: &mut ModesMessage) {
    mm.metype = getbits::<1, 5, 7>(&mm.me);
}

#[cfg(test)]
mod tests {
    use oxide1090_crc::{CrcTables, ErrorCorrection, MessageBits};
    use oxide1090_modes_message::{AirGround, DecodeResult};

    use super::{
        decode_extended_squitter, decode_fields, downlink_format, fix_df17_msgtype, message_bits,
        message_bits_as_int,
    };
    use crate::config::FixDf;
    use crate::frames::{flip, hex, message};

    const KLM1023: &str = "8d4840d6202cc371c32ce0576098";

    #[test]
    fn downlink_format_is_the_first_five_bits() {
        assert_eq!(downlink_format(&[0; 14]), 0);
        assert_eq!(downlink_format(&hex(KLM1023)), 17);
        let mut msg = [0; 14];
        msg[0] = 0xff;
        assert_eq!(downlink_format(&msg), 31);
        msg[0] = 0b0000_0111;
        assert_eq!(downlink_format(&msg), 0);
    }

    #[test]
    fn formats_from_16_up_are_long() {
        for df in 0..16 {
            assert_eq!(message_bits(df), MessageBits::Short, "DF{df}");
            assert_eq!(message_bits_as_int(message_bits(df)), 56);
        }
        for df in 16..32 {
            assert_eq!(message_bits(df), MessageBits::Long, "DF{df}");
            assert_eq!(message_bits_as_int(message_bits(df)), 112);
        }
    }

    #[test]
    fn fix_df17_changes_the_frame_and_reports_the_original_byte() {
        let tables = CrcTables::new(ErrorCorrection::OneBit);
        for (bit, df) in [(0, 1), (1, 25), (2, 21), (3, 19), (4, 16)] {
            let mut msg = hex(KLM1023);
            flip(&mut msg, bit);
            let damaged = msg;
            let mut found = downlink_format(&msg);
            assert_eq!(found, df);

            let orig = fix_df17_msgtype(&mut msg, &mut found, FixDf::Enabled, &tables);
            assert_eq!(orig, Some(damaged[0]));
            assert_eq!(found, 17);
            assert_eq!(msg, hex(KLM1023));
        }
    }

    #[test]
    fn fix_df17_leaves_everything_alone_when_it_cannot_help() {
        let tables = CrcTables::new(ErrorCorrection::OneBit);

        // A damaged payload: forcing the format to 17 does not give a zero CRC.
        let mut msg = hex(KLM1023);
        flip(&mut msg, 4);
        flip(&mut msg, 70);
        let damaged = msg;
        let mut df = downlink_format(&msg);
        assert_eq!(
            fix_df17_msgtype(&mut msg, &mut df, FixDf::Enabled, &tables),
            None
        );
        assert_eq!((msg, df), (damaged, 16));

        // A format that is not one bit from 17, even with a good CRC.
        let mut msg = hex(KLM1023);
        msg[0] = 0x60 | (msg[0] & 7);
        let before = msg;
        let mut df = downlink_format(&msg);
        assert_eq!(
            fix_df17_msgtype(&mut msg, &mut df, FixDf::Enabled, &tables),
            None
        );
        assert_eq!((msg, df), (before, 12));

        // A real DF17 has nothing to fix.
        let mut msg = hex(KLM1023);
        let mut df = 17;
        assert_eq!(
            fix_df17_msgtype(&mut msg, &mut df, FixDf::Enabled, &tables),
            None
        );
        assert_eq!(msg, hex(KLM1023));
    }

    #[test]
    fn fix_df17_needs_the_option_and_correction() {
        let mut damaged = hex(KLM1023);
        flip(&mut damaged, 4);
        let off = CrcTables::new(ErrorCorrection::Off);
        let one = CrcTables::new(ErrorCorrection::OneBit);
        for (fix_df, tables) in [(FixDf::Disabled, &one), (FixDf::Enabled, &off)] {
            let mut msg = damaged;
            let mut df = 16;
            assert_eq!(fix_df17_msgtype(&mut msg, &mut df, fix_df, tables), None);
            assert_eq!((msg, df), (damaged, 16));
        }
    }

    #[test]
    fn address_is_announced_only_for_an_accepted_message() {
        let mut mm = message(hex(KLM1023), 112);
        mm.msgtype = 17;
        mm.decode_result = DecodeResult::Bad;
        decode_fields(&mut mm);
        assert_eq!(mm.aa, 0x0048_40d6);
        assert_eq!(mm.maybe_addr, 0x0048_40d6);
        assert_eq!(mm.addr, 0);

        let mut mm = message(hex(KLM1023), 112);
        mm.msgtype = 17;
        decode_fields(&mut mm);
        assert_eq!(mm.addr, 0x0048_40d6);
    }

    #[test]
    fn capability_sets_air_ground_only_for_its_known_values() {
        for (ca, expected) in [
            (0, AirGround::Uncertain),
            (1, AirGround::Invalid),
            (2, AirGround::Invalid),
            (3, AirGround::Invalid),
            (4, AirGround::Ground),
            (5, AirGround::Airborne),
            (6, AirGround::Uncertain),
            (7, AirGround::Uncertain),
        ] {
            let mut msg = [0; 14];
            msg[0] = 0x58 | ca;
            let mut mm = message(msg, 56);
            mm.msgtype = 11;
            decode_fields(&mut mm);
            assert_eq!(mm.ca, u32::from(ca));
            assert_eq!(mm.airground, expected, "CA {ca}");
        }
    }

    #[test]
    fn only_the_fields_of_the_format_are_decoded() {
        // A frame full of ones, decoded as each format, sets just that
        // format's fields.
        let mut mm = message([0xff; 14], 112);
        mm.msgtype = 19;
        decode_fields(&mut mm);
        assert_eq!(mm, {
            let mut expected = message([0xff; 14], 112);
            expected.msgtype = 19;
            expected
        });
    }

    #[test]
    fn extended_squitter_placeholder_sets_only_the_type_code() {
        let mut mm = message(hex(KLM1023), 112);
        mm.me = [0x20, 0x2c, 0xc3, 0x71, 0xc3, 0x2c, 0xe0];
        decode_extended_squitter(&mut mm);
        assert_eq!(mm.metype, 4);
        assert_eq!(mm.mesub, 0);

        mm.me = [0xf8, 0, 0, 0, 0, 0, 0];
        decode_extended_squitter(&mut mm);
        assert_eq!(mm.metype, 31);
    }
}
