// Copyright (C) 2026 Fred Clausen
// SPDX-License-Identifier: GPL-3.0-or-later
//
// Derived from readsb's crc.c and crc.h (`modesChecksumFix`, `struct errorinfo`),
// which carry:
//
// Part of readsb, a Mode-S/ADSB/TIS message decoder.
//
// crc.h: Mode S CRC calculation and error correction.
//
// Copyright (c) 2019 Michael Wolf <michael@mictronics.de>
//
// This code is based on a detached fork of dump1090-fa.
//
// Copyright (c) 2014,2015 Oliver Jowett <oliver@mutability.co.uk>

//! The description of a correctable error pattern, and applying it.

use oxide1090_conv::ValueFrom as _;

/// The most bit errors an [`ErrorInfo`] can describe (`MODES_MAX_BITERRORS`).
pub const MAX_BIT_ERRORS: usize = 2;

/// An error-correction descriptor (`struct errorinfo`, less its padding):
/// a syndrome and the bit positions that produce it.
///
/// Bit positions use the message's own numbering: bit 0 is the most
/// significant bit of byte 0.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ErrorInfo {
    /// The CRC syndrome.
    pub syndrome: u32,
    /// The number of errors: the count of leading entries of [`bit`](Self::bit)
    /// that are valid.
    pub errors: u8,
    /// The bit positions to fix; `-1` marks an unused slot.
    pub bit: [i8; MAX_BIT_ERRORS],
}

/// The descriptor for "no errors", which [`CrcTables::diagnose`] returns for
/// syndrome 0 (C's zero-initialised static `NO_ERRORS`).
///
/// Its `bit` slots are `0`, not `-1`, exactly as in C; they are never read
/// because `errors` is 0.
///
/// [`CrcTables::diagnose`]: crate::CrcTables::diagnose
pub static NO_ERRORS: ErrorInfo = ErrorInfo {
    syndrome: 0,
    errors: 0,
    bit: [0, 0],
};

/// Flips the bits `info` lists in `msg` (`modesChecksumFix`).
///
/// Only the first `info.errors` positions are applied. A position outside
/// the 14-byte buffer (negative, or past bit 111) is skipped; C would write
/// out of bounds, and no table entry holds one.
#[inline]
pub fn fix_bit_errors(msg: &mut [u8; 14], info: &ErrorInfo) {
    for &bit in info.bit.iter().take(usize::from(info.errors)) {
        let Ok(index) = usize::value_from(bit >> 3) else {
            continue;
        };
        if let Some(byte) = msg.get_mut(index) {
            *byte ^= 0x80_u8 >> (bit & 7);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{ErrorInfo, NO_ERRORS, fix_bit_errors};

    fn info(errors: u8, bit: [i8; 2]) -> ErrorInfo {
        ErrorInfo {
            syndrome: 0,
            errors,
            bit,
        }
    }

    #[test]
    fn no_errors_is_all_zero() {
        assert_eq!(NO_ERRORS.syndrome, 0);
        assert_eq!(NO_ERRORS.errors, 0);
        assert_eq!(NO_ERRORS.bit, [0, 0]);
    }

    #[test]
    fn flips_msb_first_within_each_byte() {
        let mut msg = [0_u8; 14];
        fix_bit_errors(&mut msg, &info(2, [0, 111]));
        let mut expected = [0_u8; 14];
        expected[0] = 0x80;
        expected[13] = 0x01;
        assert_eq!(msg, expected);

        let mut msg = [0_u8; 14];
        fix_bit_errors(&mut msg, &info(1, [10, -1]));
        expected = [0_u8; 14];
        expected[1] = 0x20;
        assert_eq!(msg, expected);
    }

    #[test]
    fn applies_only_the_listed_errors() {
        let mut msg = [0_u8; 14];
        fix_bit_errors(&mut msg, &info(1, [7, 9]));
        let mut expected = [0_u8; 14];
        expected[0] = 0x01;
        assert_eq!(msg, expected);

        let mut msg = [0xaa_u8; 14];
        fix_bit_errors(&mut msg, &NO_ERRORS);
        assert_eq!(msg, [0xaa_u8; 14]);
    }

    #[test]
    fn fixing_twice_restores_the_message() {
        let original = [0x5a_u8; 14];
        let mut msg = original;
        let both = info(2, [20, 90]);
        fix_bit_errors(&mut msg, &both);
        assert_ne!(msg, original);
        fix_bit_errors(&mut msg, &both);
        assert_eq!(msg, original);
    }

    #[test]
    fn out_of_range_positions_are_skipped() {
        let mut msg = [0_u8; 14];
        fix_bit_errors(&mut msg, &info(2, [-1, 112]));
        assert_eq!(msg, [0_u8; 14]);
        fix_bit_errors(&mut msg, &info(2, [127, -128]));
        assert_eq!(msg, [0_u8; 14]);
    }
}
