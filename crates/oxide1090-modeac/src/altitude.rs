// Copyright (C) 2026 Fred Clausen
// SPDX-License-Identifier: GPL-3.0-or-later
//
// Derived from readsb's mode_ac.c (`modeACInit`, `modeAToModeC`, `modeCToModeA`,
// `internalModeAToModeC`) and readsb.h (`INVALID_ALTITUDE`), which carry:
//
// Part of readsb, a Mode-S/ADSB/TIS message decoder.
//
// mode_ac.c: Mode A/C decoder.
//
// Copyright (c) 2019 Michael Wolf <michael@mictronics.de>
//
// This code is based on a detached fork of dump1090-fa.
//
// This file incorporates work covered by the following copyright and
// license:
//
// Copyright (C) 2012 by Salvatore Sanfilippo <antirez@gmail.com>
//
// All rights reserved. (BSD-style terms, as in readsb's mode_ac.c.)

//! The Mode A to Mode C altitude tables and the lookups over them.

use oxide1090_conv::ValueFrom as _;

use crate::index::{index_to_mode_a, mode_a_to_index};

/// The number of Mode A values (four octal digits) and so the length of both tables.
const TABLE_LEN: usize = 4096;

/// The offset C's `modeCToModeA` adds to a Mode C value to index
/// [`MODE_C_TO_A_TABLE`]: the lowest Mode C value, -12, lands on index 1.
const MODE_C_BIAS: i32 = 13;

/// Returned in place of a Mode C value when a Mode A code is not a valid
/// altitude (C's `INVALID_ALTITUDE`).
pub const INVALID_ALTITUDE: i32 = -9999;

/// The Mode C value of every Mode A code, indexed by [`mode_a_to_index`]
/// (C's `modeAToCTable`).
///
/// Entry `i` is the altitude, in hundreds of feet, of the Mode A value
/// `index_to_mode_a(i)`, or [`INVALID_ALTITUDE`]. Exactly 1280 entries are
/// valid, with Mode C values -12 to 1267.
pub const MODE_A_TO_C_TABLE: [i32; TABLE_LEN] = build_mode_a_to_c_table();

/// The Mode A value of every Mode C value, indexed by the Mode C value plus
/// 13 (C's `modeCToATable`).
///
/// Entries that no valid Mode C value maps to are 0, as in C.
pub const MODE_C_TO_A_TABLE: [u32; TABLE_LEN] = build_mode_c_to_a_table();

/// The tables [`mode_a_to_mode_c`] and [`mode_c_to_mode_a`] read, as
/// `static`s so every lookup refers to one copy in read-only data rather than
/// materialising the `const`.
static MODE_A_TO_C: [i32; TABLE_LEN] = MODE_A_TO_C_TABLE;
static MODE_C_TO_A: [u32; TABLE_LEN] = MODE_C_TO_A_TABLE;

/// Converts a non-negative `i32` below 4096 to `usize`, in a `const` context
/// where neither `From` nor `TryFrom` is yet callable.
///
/// A value outside that range has its higher bits discarded; the table
/// builder checks the range before calling.
const fn small_to_usize(value: i32) -> usize {
    let mut result = 0_usize;
    let mut bit = 0;
    while bit < 12 {
        if value & (1 << bit) != 0 {
            result |= 1 << bit;
        }
        bit += 1;
    }
    result
}

#[expect(
    clippy::indexing_slicing,
    reason = "const fn: iterators are unavailable, and `slot` is bounded by the loop condition; an \
              out-of-bounds index here is a compile error, not a runtime panic"
)]
const fn build_mode_a_to_c_table() -> [i32; TABLE_LEN] {
    let mut table = [INVALID_ALTITUDE; TABLE_LEN];
    let mut slot = 0_usize;
    let mut index = 0_u32;
    while slot < TABLE_LEN {
        table[slot] = internal_mode_a_to_mode_c(index_to_mode_a(index));
        slot += 1;
        index += 1;
    }
    table
}

/// The inverse table, built as `modeACInit` does: every valid Mode C value
/// claims the slot of its biased value. C asserts that no slot is claimed
/// twice; here that is a compile-time assertion.
#[expect(
    clippy::indexing_slicing,
    reason = "const fn: iterators are unavailable, and the slot is bounded by the loop condition \
              or by the explicit range check; an out-of-bounds index here is a compile error, \
              not a runtime panic"
)]
const fn build_mode_c_to_a_table() -> [u32; TABLE_LEN] {
    let mut table = [0_u32; TABLE_LEN];
    let mut index = 0_u32;
    let mut slot = 0_usize;
    while slot < TABLE_LEN {
        let mode_a = index_to_mode_a(index);
        let biased = internal_mode_a_to_mode_c(mode_a) + MODE_C_BIAS;
        if biased >= 0 && biased < 4096 {
            let target = small_to_usize(biased);
            assert!(table[target] == 0, "two Mode A values share a Mode C value");
            table[target] = mode_a;
        }
        slot += 1;
        index += 1;
    }
    table
}

/// Decodes a Mode A value into a Mode C value (`internalModeAToModeC`):
/// the signed altitude in hundreds of feet, or [`INVALID_ALTITUDE`] when the
/// code is not a valid Mode C reply.
///
/// A code is rejected when any bit outside the sixteen Mode A bits or the
/// always-zero bit positions is set, when `D1` is set, when `C1`, `C2`, and
/// `C4` are all clear, and when the Gillham 100-foot digit is out of range.
/// This is the function the tables are built from; call [`mode_a_to_mode_c`]
/// to look a value up.
#[must_use]
pub const fn internal_mode_a_to_mode_c(mode_a: u32) -> i32 {
    // C uses `unsigned` here, but every intermediate is far below `i32::MAX`
    // and non-negative, so `i32` arithmetic gives the same result.
    let mut five_hundreds = 0_i32;
    let mut one_hundreds = 0_i32;

    // The zero bits must be zero (D1 set is illegal), and C1..C4 cannot all
    // be zero.
    if mode_a & 0xFFFF_8889 != 0 || mode_a & 0x0000_00F0 == 0 {
        return INVALID_ALTITUDE;
    }

    if mode_a & 0x0010 != 0 {
        one_hundreds ^= 0x007;
    } // C1
    if mode_a & 0x0020 != 0 {
        one_hundreds ^= 0x003;
    } // C2
    if mode_a & 0x0040 != 0 {
        one_hundreds ^= 0x001;
    } // C4

    // Remove 7s from OneHundreds (make 7 -> 5, and 5 -> 7).
    if one_hundreds & 5 == 5 {
        one_hundreds ^= 2;
    }

    // Check for invalid codes, only 1 to 5 are valid.
    if one_hundreds > 5 {
        return INVALID_ALTITUDE;
    }

    // D1 is never used for altitude.
    if mode_a & 0x0002 != 0 {
        five_hundreds ^= 0x0FF;
    } // D2
    if mode_a & 0x0004 != 0 {
        five_hundreds ^= 0x07F;
    } // D4

    if mode_a & 0x1000 != 0 {
        five_hundreds ^= 0x03F;
    } // A1
    if mode_a & 0x2000 != 0 {
        five_hundreds ^= 0x01F;
    } // A2
    if mode_a & 0x4000 != 0 {
        five_hundreds ^= 0x00F;
    } // A4

    if mode_a & 0x0100 != 0 {
        five_hundreds ^= 0x007;
    } // B1
    if mode_a & 0x0200 != 0 {
        five_hundreds ^= 0x003;
    } // B2
    if mode_a & 0x0400 != 0 {
        five_hundreds ^= 0x001;
    } // B4

    // Correct order of OneHundreds.
    if five_hundreds & 1 != 0 {
        one_hundreds = 6 - one_hundreds;
    }

    five_hundreds * 5 + one_hundreds - 13
}

/// Given a (hex) Mode A value, returns the Mode C value (a signed multiple
/// of 100 feet), or [`INVALID_ALTITUDE`] if it is not a valid Mode C value
/// (`modeAToModeC`).
///
/// Like C, this reports "invalid" in-band so call sites port one-to-one.
/// Bits of `mode_a` outside the twelve Mode A data bits are ignored by the
/// table lookup, exactly as C's `modeAToIndex` ignores them; use
/// [`internal_mode_a_to_mode_c`] to have them reject the code instead.
#[must_use]
pub fn mode_a_to_mode_c(mode_a: u32) -> i32 {
    usize::value_from(mode_a_to_index(mode_a))
        .ok()
        .and_then(|index| MODE_A_TO_C.get(index))
        .copied()
        .unwrap_or(INVALID_ALTITUDE)
}

/// Given a Mode C value (a signed multiple of 100 feet), returns the Mode A
/// value, or 0 if it is not a valid Mode C value (`modeCToModeA`).
///
/// Valid Mode C values are -12 to 1267.
#[must_use]
pub fn mode_c_to_mode_a(mode_c: i32) -> u32 {
    // C's `modeC += 13` overflows (undefined behaviour) only for values near
    // `i32::MAX`; wrapped, those are negative and so rejected, which is what
    // the compiled C does.
    usize::value_from(mode_c.wrapping_add(MODE_C_BIAS))
        .ok()
        .and_then(|index| MODE_C_TO_A.get(index))
        .copied()
        .unwrap_or(0)
}
