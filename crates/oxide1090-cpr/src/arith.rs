// Copyright (C) 2026 Fred Clausen
// SPDX-License-Identifier: GPL-3.0-or-later
//
// Derived from readsb's cpr.c and cpr.h, which carry:
//
// Part of readsb, a Mode-S/ADSB/TIS message decoder.
//
// cpr.c - Compact Position Reporting decoder and tests
//
// Copyright (c) 2019 Michael Wolf <michael@mictronics.de>
//
// This code is based on a detached fork of dump1090-fa.
//
// Copyright (c) 2014,2015 Oliver Jowett <oliver@mutability.co.uk>
//
// This file incorporates work covered by the following copyright and
// license:
//
// Copyright (C) 2012 by Salvatore Sanfilippo <antirez@gmail.com>
//
// All rights reserved. (BSD-style terms, as in readsb's cpr.c.)

//! The integer and floating-point helpers of `cpr.c`: the always-positive
//! modulo operations, C's wrap of a field into `int`, and C's `(int)` of a
//! `double` that has been through `floor`.
//!
//! The in-range conversions are inline (`oxide1090_conv`), because on the
//! baseline x86-64 target `f64::floor` and `f64::trunc` are library calls
//! that C's compiler inlines. NaN and out-of-range values are undefined in C
//! and take the cold path through `oxide1090_cparse::c_double_to_i32_trunc`,
//! which reproduces the target's result.

use oxide1090_conv::{floor_f64, floor_f64_to_i32, integral_f64_to_i32};
use oxide1090_cparse::c_double_to_i32_trunc;

use crate::fmod::fmod;

/// The CPR field range: latitude and longitude are 17 bits, so a field divided
/// by this is a fraction of a cell (C's literal `131072`).
pub(crate) const CPR_SCALE: f64 = 131_072.0;

/// Reinterprets a CPR field the way C's `int` parameter receives it.
///
/// A real field is 17 bits and passes through unchanged. A larger `u32`
/// wraps to a negative `int`, exactly as converting it for C's `int`
/// parameter does, so out-of-range inputs behave as C's do.
pub(crate) const fn c_int(raw: u32) -> i32 {
    i32::from_ne_bytes(raw.to_ne_bytes())
}

/// C's `(int) floor(x)`.
///
/// NaN and a floor outside `i32` are undefined behaviour in C; they give the
/// target's result (see [`c_double_to_i32_trunc`]).
pub(crate) fn c_floor_int(x: f64) -> i32 {
    floor_f64_to_i32(x).unwrap_or_else(|_| c_double_to_i32_trunc(floor_f64(x)))
}

/// C's `(int) x` for an `x` that is already integral (a `floor`, or the sum of
/// two).
///
/// NaN and a value outside `i32` are undefined behaviour in C; they give the
/// target's result (see [`c_double_to_i32_trunc`]).
pub(crate) fn c_integral_int(x: f64) -> i32 {
    integral_f64_to_i32(x).unwrap_or_else(|_| c_double_to_i32_trunc(x))
}

/// C's `cprModInt`: `a % b`, made non-negative by adding `b`.
pub(crate) const fn mod_int(a: i32, b: i32) -> i32 {
    let res = a % b;
    if res < 0 { res + b } else { res }
}

/// C's `cprModDouble`: `fmod(a, b)`, made non-negative by adding `b`.
///
/// [`fmod`] is C's `fmod` bit-for-bit (the result is exact, with the sign of
/// `a`, and `fmod(-0.0, b)` is `-0.0`), evaluated inline for the small
/// quotients CPR produces.
pub(crate) fn mod_double(a: f64, b: f64) -> f64 {
    let res = fmod(a, b);
    if res < 0.0 { res + b } else { res }
}

#[cfg(test)]
mod tests {
    use super::{c_floor_int, c_int, c_integral_int, mod_double, mod_int};

    #[test]
    fn mod_int_is_never_negative() {
        assert_eq!(mod_int(7, 60), 7);
        assert_eq!(mod_int(60, 60), 0);
        assert_eq!(mod_int(-1, 60), 59);
        assert_eq!(mod_int(-60, 60), 0);
        assert_eq!(mod_int(-61, 59), 57);
        assert_eq!(mod_int(i32::MIN, 60), 52);
    }

    #[test]
    fn mod_double_is_never_negative() {
        assert_eq!(mod_double(7.5, 6.0).to_bits(), 1.5_f64.to_bits());
        assert_eq!(mod_double(-1.5, 6.0).to_bits(), 4.5_f64.to_bits());
        // fmod keeps the dividend's sign for zero, and -0.0 is not `< 0`.
        assert_eq!(mod_double(-0.0, 6.0).to_bits(), (-0.0_f64).to_bits());
        assert_eq!(mod_double(-6.0, 6.0).to_bits(), (-0.0_f64).to_bits());
        assert!(mod_double(f64::INFINITY, 6.0).is_nan());
        assert_eq!(mod_double(3.0, f64::INFINITY).to_bits(), 3.0_f64.to_bits());
    }

    #[test]
    fn c_floor_int_floors_then_converts() {
        assert_eq!(c_floor_int(2.9), 2);
        assert_eq!(c_floor_int(-0.5), -1);
        assert_eq!(c_floor_int(-3.0), -3);
        assert_eq!(c_floor_int(2_147_483_647.9), i32::MAX);
        assert_eq!(c_floor_int(-2_147_483_648.0), i32::MIN);
    }

    #[test]
    fn c_integral_int_converts_an_integral_value() {
        assert_eq!(c_integral_int(2.0), 2);
        assert_eq!(c_integral_int(-3.0), -3);
        assert_eq!(c_integral_int(f64::from(i32::MAX)), i32::MAX);
        assert_eq!(c_integral_int(f64::from(i32::MIN)), i32::MIN);
    }

    #[cfg(target_arch = "x86_64")]
    #[test]
    fn out_of_range_and_nan_give_the_x86_64_value() {
        for x in [2_147_483_648.0, -2_147_483_649.0, f64::NAN, f64::INFINITY] {
            assert_eq!(c_floor_int(x), i32::MIN, "{x}");
            assert_eq!(c_integral_int(x), i32::MIN, "{x}");
        }
    }

    #[cfg(target_arch = "aarch64")]
    #[test]
    fn out_of_range_saturates_and_nan_is_zero_on_aarch64() {
        for x in [2_147_483_648.0, f64::INFINITY] {
            assert_eq!(c_floor_int(x), i32::MAX, "{x}");
            assert_eq!(c_integral_int(x), i32::MAX, "{x}");
        }
        for x in [-2_147_483_649.0, f64::NEG_INFINITY] {
            assert_eq!(c_floor_int(x), i32::MIN, "{x}");
            assert_eq!(c_integral_int(x), i32::MIN, "{x}");
        }
        assert_eq!(c_floor_int(f64::NAN), 0);
        assert_eq!(c_integral_int(f64::NAN), 0);
    }

    #[test]
    fn c_int_wraps_like_a_c_conversion() {
        assert_eq!(c_int(131_071), 131_071);
        assert_eq!(c_int(0x7fff_ffff), i32::MAX);
        assert_eq!(c_int(0x8000_0000), i32::MIN);
        assert_eq!(c_int(u32::MAX), -1);
    }
}
