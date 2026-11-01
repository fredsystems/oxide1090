// Copyright (C) 2026 Fred Clausen
// SPDX-License-Identifier: GPL-3.0-or-later
//
// Derived from readsb's mode_s.c (`scoreModesMessage`, `correct_aa_field`), which carries:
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

//! Scoring how plausible a frame looks, before it is decoded.

use oxide1090_bits::getbits;
use oxide1090_crc::{CrcTables, ErrorInfo, MessageBits, modes_checksum};
use oxide1090_icao_filter::{IcaoFilter, Membership};

use crate::config::FixDf;
use crate::df::{downlink_format, fix_df17_msgtype, message_bits};

/// The score of a frame that is too short, has no recognisable format, or has
/// a CRC error that cannot be repaired.
const BAD: i32 = -2;

/// The score of a frame that may be valid but whose address could not be
/// validated against a known ICAO address.
const UNKNOWN_ADDRESS: i32 = -1;

/// Corrects a decoded native-endian Address Announced field (from bits 8-31)
/// if it is affected by the given error syndrome (`correct_aa_field`).
///
/// Updates `addr` and returns how many of the errors were in the address
/// field; 0 means it was unaffected.
pub(crate) fn correct_aa_field(addr: &mut u32, ei: ErrorInfo) -> u32 {
    let mut addr_errors = 0;

    for &bit in ei.bit.iter().take(usize::from(ei.errors)) {
        if (8..=31).contains(&bit) {
            // `bit` is 8 to 31 here, so its magnitude is the bit number.
            *addr ^= 1 << (31 - u32::from(bit.unsigned_abs()));
            addr_errors += 1;
        }
    }

    addr_errors
}

/// Scores how plausible a Mode S message looks (`scoreModesMessage`): the
/// more positive, the more reliable the message is.
///
/// The scores the code produces, which differ from the comment above C's
/// function for two-bit errors (the code divides, the comment says 450 and
/// 350):
///
/// - 1000: DF0/4/5/16/20/21 with a CRC-derived address matching a known
///   aircraft;
/// - DF17/18: 1800 with a known address and 1400 with an unknown one, divided
///   (as integers) by one plus the number of bit errors, so 900 and 700 for
///   one error and 600 and 466 for two. A DF17 whose downlink format needed
///   repairing scores 900 or 700;
/// - DF11: 1600 with IID 0, a good CRC and a known address; 750 for IID 0
///   and an unknown address; 1000 with IID not 0 and a known address; 800
///   with a one-bit error and a known address;
/// - -1: the message may be valid, but its address is unknown;
/// - -2: a bad message or an unrepairable CRC error.
///
/// DF24 to DF31 (Comm-D) score -2: `ENABLE_DF24` is unset in the reference.
///
/// C takes the frame by mutable pointer and flips a bit while it probes for a
/// repairable DF17, restoring it before it returns; this works on a copy.
pub(crate) fn score_message(
    crc: &CrcTables,
    icao: &IcaoFilter,
    fix_df: FixDf,
    frame: &[u8; 14],
    validbits: u32,
) -> i32 {
    if validbits < 56 {
        return BAD;
    }

    let mut msg = *frame;
    let mut msgtype = downlink_format(&msg); // Downlink Format

    if validbits >= MessageBits::Long.bits()
        && fix_df17_msgtype(&mut msg, &mut msgtype, fix_df, crc).is_some()
    {
        msg = *frame; // restore the byte
        // DF17 message with 1 bit error, return the correct score
        return if icao.test(getbits::<9, 32, 14>(&msg)) == Membership::Present {
            1800 / 2
        } else {
            1400 / 2
        };
    }

    let msgbits = message_bits(msgtype);

    if validbits < msgbits.bits() {
        return BAD;
    }

    // discard messages which have only zeros in the first short msg bytes
    if msg.iter().take(7).all(|&byte| byte == 0) {
        return BAD;
    }

    let syndrome = modes_checksum(&msg, msgbits);

    match msgtype {
        // short air-air surveillance, surveillance altitude and identity
        // replies, long air-air surveillance, and the Comm-B replies
        0 | 4 | 5 | 16 | 20 | 21 => {
            if icao.test(syndrome) == Membership::Present {
                1000
            } else {
                UNKNOWN_ADDRESS
            }
        }

        // All-call reply
        11 => score_all_call(crc, icao, &msg, syndrome),

        // Extended squitter, and extended squitter from a non-transponder
        17 | 18 => {
            let Some(ei) = crc.diagnose(syndrome, msgbits) else {
                return BAD; // can't correct errors
            };

            // fix any errors in the address field
            let mut addr = getbits::<9, 32, 14>(&msg);
            correct_aa_field(&mut addr, *ei);

            let divisor = i32::from(ei.errors) + 1;
            if icao.test(addr) == Membership::Present {
                1800 / divisor
            } else {
                1400 / divisor
            }
        }

        // unknown message type
        _ => BAD,
    }
}

/// The score of a DF11 all-call reply whose CRC syndrome is `syndrome`.
fn score_all_call(crc: &CrcTables, icao: &IcaoFilter, msg: &[u8; 14], syndrome: u32) -> i32 {
    let iid = syndrome & 0x7f;
    let mut addr = getbits::<9, 32, 14>(msg);

    if syndrome & 0x00ff_ff80 != 0 {
        // Try to diagnose based on the _full_ CRC
        // i.e. under the assumption that IID = 0
        let Some(ei) = crc.diagnose(syndrome, MessageBits::Short) else {
            return BAD; // can't correct errors
        };

        // see crc.c comments: we do not attempt to fix
        // more than single-bit errors, as two-bit
        // errors are ambiguous in DF11.
        if ei.errors > 1 {
            return BAD; // can't correct errors
        }

        // fix any errors in the address field
        correct_aa_field(&mut addr, *ei);

        // here, IID = 0 implicitly
        return if icao.test(addr) == Membership::Present {
            800
        } else {
            UNKNOWN_ADDRESS
        };
    }

    // CRC was correct (ish)
    match (iid, icao.test(addr)) {
        (0, Membership::Present) => 1600,
        (0, Membership::Absent) => 750,
        (_, Membership::Present) => 1000,
        (_, Membership::Absent) => UNKNOWN_ADDRESS,
    }
}

#[cfg(test)]
mod tests {
    use oxide1090_crc::{ErrorCorrection, ErrorInfo, MessageBits};

    use super::correct_aa_field;
    use crate::config::{DecodeConfig, FixDf};
    use crate::decoder::Decoder;
    use crate::frames::{flip, hex, pad, with_syndrome};

    const KLM1023: &str = "8d4840d6202cc371c32ce0576098";
    const KLM_ADDR: u32 = 0x0048_40d6;
    const SENDER: u32 = 0x00ab_cdef;

    fn decoder(correction: ErrorCorrection) -> Decoder {
        Decoder::new(correction, DecodeConfig::default())
    }

    fn knowing(correction: ErrorCorrection, addrs: &[u32]) -> Decoder {
        let mut decoder = decoder(correction);
        for &addr in addrs {
            decoder.icao_filter_mut().add(addr);
        }
        decoder
    }

    fn df11(addr: u32, syndrome: u32) -> [u8; 14] {
        let [_, a, b, c] = addr.to_be_bytes();
        with_syndrome(&[0x5d, a, b, c], MessageBits::Short, syndrome)
    }

    fn info(errors: u8, bit: [i8; 2]) -> ErrorInfo {
        ErrorInfo {
            syndrome: 0,
            errors,
            bit,
        }
    }

    #[test]
    fn short_inputs_and_zero_frames_are_bad() {
        let decoder = decoder(ErrorCorrection::OneBit);
        for validbits in [0, 1, 55] {
            assert_eq!(decoder.score(&hex(KLM1023), validbits), -2);
        }
        assert_eq!(decoder.score(&[0; 14], 56), -2);
        assert_eq!(decoder.score(&[0; 14], 112), -2);
        // Only the first seven bytes decide.
        let mut frame = [0; 14];
        frame[12] = 1;
        assert_eq!(decoder.score(&frame, 112), -2);
    }

    #[test]
    fn a_frame_longer_than_its_valid_bits_is_bad() {
        let decoder = decoder(ErrorCorrection::OneBit);
        assert_eq!(decoder.score(&hex(KLM1023), 56), -2);
        assert_eq!(decoder.score(&hex(KLM1023), 111), -2);
        assert_eq!(decoder.score(&hex(KLM1023), 112), 1400);
        // Extra valid bits do not matter.
        assert_eq!(decoder.score(&df11(SENDER, 0), 112), 750);
    }

    #[test]
    fn address_parity_formats_score_1000_for_a_known_sender() {
        let known = knowing(ErrorCorrection::OneBit, &[SENDER]);
        let unknown = decoder(ErrorCorrection::OneBit);
        let short = |first: u8| with_syndrome(&[first, 0, 0, 0], MessageBits::Short, SENDER);
        let long = |first: u8| {
            let mut body = vec![first, 0, 0, 0];
            body.extend_from_slice(&[0; 7]);
            with_syndrome(&body, MessageBits::Long, SENDER)
        };
        for frame in [
            short(0x00),
            short(0x20),
            short(0x28),
            long(0x80),
            long(0xa0),
            long(0xa8),
        ] {
            let validbits = if frame[0] >> 3 >= 16 { 112 } else { 56 };
            assert_eq!(known.score(&frame, validbits), 1000, "DF{}", frame[0] >> 3);
            assert_eq!(unknown.score(&frame, validbits), -1, "DF{}", frame[0] >> 3);
        }
    }

    #[test]
    fn comm_d_and_other_formats_score_bad() {
        // ENABLE_DF24 is unset in the reference.
        let known = knowing(ErrorCorrection::OneBit, &[SENDER]);
        for df in [24_u8, 25, 26, 27, 28, 29, 30, 31] {
            let mut body = vec![df << 3];
            body.extend_from_slice(&[0; 10]);
            let frame = with_syndrome(&body, MessageBits::Long, SENDER);
            assert_eq!(known.score(&frame, 112), -2, "DF{df}");
        }
        for df in [1_u8, 2, 3, 6, 7, 8, 9, 10, 12, 13, 14, 15, 19, 22, 23] {
            let frame = pad(&[df << 3, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13]);
            assert_eq!(known.score(&frame, 112), -2, "DF{df}");
        }
    }

    #[test]
    fn df11_scores_by_interrogator_and_sender() {
        let known = knowing(ErrorCorrection::OneBit, &[SENDER]);
        let unknown = decoder(ErrorCorrection::OneBit);
        assert_eq!(known.score(&df11(SENDER, 0), 56), 1600);
        assert_eq!(unknown.score(&df11(SENDER, 0), 56), 750);
        assert_eq!(known.score(&df11(SENDER, 0x25), 56), 1000);
        assert_eq!(unknown.score(&df11(SENDER, 0x25), 56), -1);
        assert_eq!(known.score(&df11(SENDER, 0x7f), 56), 1000);
    }

    #[test]
    fn df11_one_bit_errors_score_800_and_two_bit_errors_are_bad() {
        let mut one = df11(SENDER, 0);
        flip(&mut one, 30);
        let mut two = one;
        flip(&mut two, 40);

        let known = knowing(ErrorCorrection::TwoBit, &[SENDER]);
        let unknown = decoder(ErrorCorrection::TwoBit);
        assert_eq!(known.score(&one, 56), 800);
        assert_eq!(unknown.score(&one, 56), -1);
        assert_eq!(known.score(&two, 56), -2);

        let off = knowing(ErrorCorrection::Off, &[SENDER]);
        assert_eq!(off.score(&one, 56), -2);
    }

    #[test]
    fn df11_error_in_the_address_is_corrected_before_the_filter_is_tested() {
        // The filter holds the sender's true address, not the damaged one.
        let mut one = df11(SENDER, 0);
        flip(&mut one, 12);
        let known = knowing(ErrorCorrection::OneBit, &[SENDER]);
        assert_eq!(known.score(&one, 56), 800);
        // A filter holding the damaged address does not help.
        let [_, a, b, c] = (SENDER ^ (1 << 19)).to_be_bytes();
        assert_eq!(&one[1..4], &[a, b, c]);
        let damaged = knowing(ErrorCorrection::OneBit, &[SENDER ^ (1 << 19)]);
        assert_eq!(damaged.score(&one, 56), -1);
    }

    #[test]
    fn df17_scores_divide_by_the_error_count_plus_one() {
        let frame = hex(KLM1023);
        let known = knowing(ErrorCorrection::TwoBit, &[KLM_ADDR]);
        let unknown = decoder(ErrorCorrection::TwoBit);
        assert_eq!(known.score(&frame, 112), 1800);
        assert_eq!(unknown.score(&frame, 112), 1400);

        let mut one = frame;
        flip(&mut one, 70);
        assert_eq!(known.score(&one, 112), 900);
        assert_eq!(unknown.score(&one, 112), 700);

        // The code gives 600 and 466; C's comment says 450 and 350.
        let mut two = one;
        flip(&mut two, 90);
        assert_eq!(known.score(&two, 112), 600);
        assert_eq!(unknown.score(&two, 112), 466);

        let mut three = two;
        flip(&mut three, 60);
        assert_eq!(known.score(&three, 112), -2);
    }

    #[test]
    fn df17_with_too_few_correction_bits_is_bad() {
        let mut two = hex(KLM1023);
        flip(&mut two, 70);
        flip(&mut two, 90);
        assert_eq!(decoder(ErrorCorrection::OneBit).score(&two, 112), -2);
        assert_eq!(decoder(ErrorCorrection::Off).score(&two, 112), -2);
        let mut one = hex(KLM1023);
        flip(&mut one, 70);
        assert_eq!(decoder(ErrorCorrection::Off).score(&one, 112), -2);
    }

    #[test]
    fn df17_error_in_the_address_is_corrected_before_the_filter_is_tested() {
        let mut frame = hex(KLM1023);
        flip(&mut frame, 20);
        let known = knowing(ErrorCorrection::OneBit, &[KLM_ADDR]);
        assert_eq!(known.score(&frame, 112), 900);
        assert_eq!(decoder(ErrorCorrection::OneBit).score(&frame, 112), 700);
    }

    #[test]
    fn df17_with_a_repairable_format_scores_half() {
        for bit in 0..5 {
            let mut frame = hex(KLM1023);
            flip(&mut frame, bit);
            let known = knowing(ErrorCorrection::OneBit, &[KLM_ADDR]);
            assert_eq!(known.score(&frame, 112), 900, "bit {bit}");
            assert_eq!(decoder(ErrorCorrection::OneBit).score(&frame, 112), 700);
            // Scoring does not repair the caller's frame.
            assert_ne!(frame[0] >> 3, 17);
        }
    }

    #[test]
    fn a_repairable_format_needs_fix_df_and_correction() {
        let mut frame = hex(KLM1023);
        flip(&mut frame, 4); // DF16: address/parity
        let disabled = DecodeConfig {
            fix_df: FixDf::Disabled,
            ..DecodeConfig::default()
        };
        assert_eq!(
            Decoder::new(ErrorCorrection::OneBit, disabled).score(&frame, 112),
            -1
        );
        assert_eq!(decoder(ErrorCorrection::Off).score(&frame, 112), -1);
        // With the repair on, only 112 valid bits are probed.
        assert_eq!(decoder(ErrorCorrection::OneBit).score(&frame, 112), 700);
        assert_eq!(decoder(ErrorCorrection::OneBit).score(&frame, 56), -2);
    }

    #[test]
    fn correct_aa_field_flips_only_address_bits() {
        let mut addr = 0x00ab_cdef;
        assert_eq!(correct_aa_field(&mut addr, info(0, [0, 0])), 0);
        assert_eq!(addr, 0x00ab_cdef);

        // Message bit 8 is the address's most significant bit, 31 the least.
        assert_eq!(correct_aa_field(&mut addr, info(1, [8, -1])), 1);
        assert_eq!(addr, 0x00ab_cdef ^ 0x0080_0000);
        assert_eq!(correct_aa_field(&mut addr, info(1, [31, -1])), 1);
        assert_eq!(addr, 0x00ab_cdef ^ 0x0080_0001);

        // Outside the address field, or not listed in `errors`: unaffected.
        let before = addr;
        assert_eq!(correct_aa_field(&mut addr, info(2, [7, 32])), 0);
        assert_eq!(correct_aa_field(&mut addr, info(1, [5, 20])), 0);
        assert_eq!(correct_aa_field(&mut addr, info(2, [111, 0])), 0);
        assert_eq!(addr, before);

        // One of two errors in the address.
        assert_eq!(correct_aa_field(&mut addr, info(2, [100, 19])), 1);
        assert_eq!(addr, before ^ (1 << 12));
    }
}
