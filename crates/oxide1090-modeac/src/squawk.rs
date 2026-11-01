// Copyright (C) 2026 Fred Clausen
// SPDX-License-Identifier: GPL-3.0-or-later
//
// Derived from readsb's track.h (`squawkHex2Dec`, `squawkDec2Hex`), which carries:
//
// Part of readsb, a Mode-S/ADSB/TIS message decoder.
//
// track.h: aircraft state tracking prototypes
//
// Copyright (c) 2019 Michael Wolf <michael@mictronics.de>
//
// This code is based on a detached fork of dump1090-fa.
//
// Copyright (c) 2014-2016 Oliver Jowett <oliver@mutability.co.uk>
//
// This file incorporates work covered by the following copyright and
// license:
//
// Copyright (C) 2012 by Salvatore Sanfilippo <antirez@gmail.com>
//
// All rights reserved. (BSD-style terms, as in readsb's track.h.)

//! Squawk conversion between hex (one digit per nibble) and decimal.

/// Converts a (hex) squawk to a (dec) squawk (`squawkHex2Dec`).
///
/// A hex squawk `0x1200` is the decimal number `1200`. Only the low 16 bits
/// are read, and a nibble above 9 contributes its full value, as in C.
#[must_use]
pub const fn squawk_hex_to_dec(squawk: u32) -> u32 {
    (squawk & 0xf000) / 0x1000 * 1000
        + (squawk & 0x0f00) / 0x100 * 100
        + (squawk & 0x00f0) / 0x10 * 10
        + (squawk & 0x000f)
}

/// Converts a (dec) squawk to a (hex) squawk (`squawkDec2Hex`).
///
/// The inverse of [`squawk_hex_to_dec`] for a decimal squawk of at most four
/// digits; digits above the fourth are discarded.
#[must_use]
pub const fn squawk_dec_to_hex(squawk: u32) -> u32 {
    (squawk / 1000 % 10) * 16 * 16 * 16
        + (squawk / 100 % 10) * 16 * 16
        + (squawk / 10 % 10) * 16
        + (squawk % 10)
}

#[cfg(test)]
mod tests {
    use super::{squawk_dec_to_hex, squawk_hex_to_dec};

    #[test]
    fn hex_to_dec_reads_each_nibble_as_a_digit() {
        assert_eq!(squawk_hex_to_dec(0x0000), 0);
        assert_eq!(squawk_hex_to_dec(0x1200), 1200);
        assert_eq!(squawk_hex_to_dec(0x7700), 7700);
        assert_eq!(squawk_hex_to_dec(0x7500), 7500);
        assert_eq!(squawk_hex_to_dec(0x7777), 7777);
        assert_eq!(squawk_hex_to_dec(0x0123), 123);
    }

    #[test]
    fn hex_to_dec_ignores_bits_above_the_low_sixteen() {
        assert_eq!(squawk_hex_to_dec(0xABCD_1200), 1200);
    }

    #[test]
    fn hex_to_dec_adds_nibbles_above_nine_at_full_value() {
        assert_eq!(squawk_hex_to_dec(0x000A), 10);
        assert_eq!(squawk_hex_to_dec(0x00F0), 150);
        assert_eq!(squawk_hex_to_dec(0x0F00), 1500);
        assert_eq!(squawk_hex_to_dec(0xF000), 15000);
        assert_eq!(squawk_hex_to_dec(0xFFFF), 15000 + 1500 + 150 + 15);
    }

    #[test]
    fn dec_to_hex_writes_each_digit_as_a_nibble() {
        assert_eq!(squawk_dec_to_hex(0), 0x0000);
        assert_eq!(squawk_dec_to_hex(1200), 0x1200);
        assert_eq!(squawk_dec_to_hex(7700), 0x7700);
        assert_eq!(squawk_dec_to_hex(7777), 0x7777);
        assert_eq!(squawk_dec_to_hex(123), 0x0123);
    }

    #[test]
    fn dec_to_hex_drops_digits_above_the_fourth() {
        assert_eq!(squawk_dec_to_hex(12345), 0x2345);
    }

    #[test]
    fn conversions_round_trip_for_four_digit_squawks() {
        for squawk in 0..10_000 {
            assert_eq!(squawk_hex_to_dec(squawk_dec_to_hex(squawk)), squawk);
        }
    }
}
