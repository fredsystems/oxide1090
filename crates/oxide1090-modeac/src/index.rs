// Copyright (C) 2026 Fred Clausen
// SPDX-License-Identifier: GPL-3.0-or-later
//
// Derived from readsb's track.h (`modeAToIndex`, `indexToModeA`), which carries:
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

//! Packing a Mode A value into a 0-4095 index and back.

/// Converts a (hex) Mode A value to a 0-4095 index (`modeAToIndex`).
///
/// Each octal digit of the squawk sits in the low three bits of a nibble;
/// the index drops the zero bit above each. Any other bit of `mode_a` is
/// discarded, so the result is always below 4096.
#[must_use]
pub const fn mode_a_to_index(mode_a: u32) -> u32 {
    (mode_a & 0x0007)
        | ((mode_a & 0x0070) >> 1)
        | ((mode_a & 0x0700) >> 2)
        | ((mode_a & 0x7000) >> 3)
}

/// Converts a 0-4095 index to a (hex) Mode A value (`indexToModeA`).
///
/// The inverse of [`mode_a_to_index`] over valid Mode A values. Bits of
/// `index` at or above bit 12 are discarded.
#[must_use]
pub const fn index_to_mode_a(index: u32) -> u32 {
    (index & 0o007) | ((index & 0o070) << 1) | ((index & 0o700) << 2) | ((index & 0o7000) << 3)
}

#[cfg(test)]
mod tests {
    use super::{index_to_mode_a, mode_a_to_index};

    #[test]
    fn mode_a_to_index_packs_each_octal_digit() {
        assert_eq!(mode_a_to_index(0x0000), 0);
        assert_eq!(mode_a_to_index(0x0007), 0o0007);
        assert_eq!(mode_a_to_index(0x0070), 0o0070);
        assert_eq!(mode_a_to_index(0x0700), 0o0700);
        assert_eq!(mode_a_to_index(0x7000), 0o7000);
        assert_eq!(mode_a_to_index(0x7777), 0o7777);
        assert_eq!(mode_a_to_index(0x1200), 0o1200);
    }

    #[test]
    fn mode_a_to_index_drops_bits_outside_the_data_bits() {
        assert_eq!(mode_a_to_index(0x8888), 0);
        assert_eq!(mode_a_to_index(0xFFFF_FFFF), 0o7777);
        assert_eq!(mode_a_to_index(0x0008), 0);
    }

    #[test]
    fn index_to_mode_a_spreads_each_octal_digit() {
        assert_eq!(index_to_mode_a(0), 0);
        assert_eq!(index_to_mode_a(0o7777), 0x7777);
        assert_eq!(index_to_mode_a(0o1200), 0x1200);
        assert_eq!(index_to_mode_a(0o0007), 0x0007);
    }

    #[test]
    fn index_to_mode_a_drops_bits_above_the_index() {
        assert_eq!(index_to_mode_a(0x1000), 0);
        assert_eq!(index_to_mode_a(0xFFFF_FFFF), 0x7777);
    }

    #[test]
    fn conversions_round_trip() {
        for index in 0..4096 {
            assert_eq!(mode_a_to_index(index_to_mode_a(index)), index);
        }
    }
}
