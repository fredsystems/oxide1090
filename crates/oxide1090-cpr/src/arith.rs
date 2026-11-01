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
//! modulo operations and C's conversions between `int` and `double`.

use oxide1090_conv::{ApproxFrom, RoundToZero};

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

/// C's `cprModInt`: `a % b`, made non-negative by adding `b`.
pub(crate) const fn mod_int(a: i32, b: i32) -> i32 {
    let res = a % b;
    if res < 0 { res + b } else { res }
}

/// C's `cprModDouble`: `fmod(a, b)`, made non-negative by adding `b`.
///
/// Rust's `%` on `f64` is C's `fmod` (the result is exact, with the sign of
/// `a`, and `fmod(-0.0, b)` is `-0.0`).
pub(crate) fn mod_double(a: f64, b: f64) -> f64 {
    let res = a % b;
    if res < 0.0 { res + b } else { res }
}

/// C's `(int) x` for a value that was already passed through `floor`.
///
/// Out of range or NaN is undefined behaviour in C. It is unreachable for any
/// real reference position: a result that needs it is rejected by the checks
/// that follow either way. This returns `i32::MIN`, the value x86-64's
/// `cvttsd2si` produces for every such input, so the port matches the
/// reference binary there.
pub(crate) fn c_trunc(x: f64) -> i32 {
    <i32 as ApproxFrom<f64, RoundToZero>>::approx_from(x).unwrap_or(i32::MIN)
}

#[cfg(test)]
mod tests {
    use super::{c_int, c_trunc, mod_double, mod_int};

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
    fn c_trunc_truncates_and_saturates_to_the_x86_value() {
        assert_eq!(c_trunc(2.0), 2);
        assert_eq!(c_trunc(-3.0), -3);
        assert_eq!(c_trunc(-2.9), -2);
        assert_eq!(c_trunc(f64::from(i32::MAX)), i32::MAX);
        assert_eq!(c_trunc(f64::from(i32::MIN)), i32::MIN);
        assert_eq!(c_trunc(2_147_483_648.0), i32::MIN);
        assert_eq!(c_trunc(f64::NAN), i32::MIN);
        assert_eq!(c_trunc(f64::INFINITY), i32::MIN);
    }

    #[test]
    fn c_int_wraps_like_a_c_conversion() {
        assert_eq!(c_int(131_071), 131_071);
        assert_eq!(c_int(0x7fff_ffff), i32::MAX);
        assert_eq!(c_int(0x8000_0000), i32::MIN);
        assert_eq!(c_int(u32::MAX), -1);
    }
}
