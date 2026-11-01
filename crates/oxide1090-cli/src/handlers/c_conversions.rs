// Copyright (C) 2026 Fred Clausen
// SPDX-License-Identifier: GPL-3.0-or-later

//! The C conversions `parse_opt` relies on that Rust spells differently: an integer narrowed to a
//! smaller type (low bits kept), an `int` reinterpreted as `uint32_t`, `nearbyint`, and a
//! `double` stored into a `float`.
//!
//! readsb gets all of these implicitly from assignments and casts. The two's-complement narrowing
//! and the reinterpretation are implementation-defined in C and are the same on every target
//! GCC supports; `double` to `float` rounds to nearest even, and out-of-range finite values become
//! infinities, as the hardware conversion does. Float-to-integer casts, which C leaves undefined
//! for NaN and out-of-range values, live in `oxide1090-cparse`
//! (`c_double_to_i32_trunc`, `c_double_to_i64_trunc`).
//!
//! No `as` casts: every function destructures `to_le_bytes`, as `oxide1090-cparse`'s `atoi` does.

use oxide1090_conv::{ApproxFrom, ConvError, RoundToNearestEven};

/// C `(int) value` for a `long`: the low 32 bits, as two's complement.
pub(super) const fn low_i32(value: i64) -> i32 {
    let [a, b, c, d, ..] = value.to_le_bytes();
    i32::from_le_bytes([a, b, c, d])
}

/// C `(uint32_t) value` for a `long`: the low 32 bits.
pub(super) const fn low_u32(value: i64) -> u32 {
    let [a, b, c, d, ..] = value.to_le_bytes();
    u32::from_le_bytes([a, b, c, d])
}

/// C `(int8_t) value` for an `int`: the low 8 bits, as two's complement.
pub(super) const fn low_i8(value: i32) -> i8 {
    let [a, ..] = value.to_le_bytes();
    i8::from_le_bytes([a])
}

/// C `(uint32_t) value` for an `int`: the same 32 bits read as unsigned.
pub(super) const fn reinterpret_u32(value: i32) -> u32 {
    u32::from_le_bytes(value.to_le_bytes())
}

/// C `nearbyint(value)` in the default rounding mode: halves round to the even neighbour.
pub(super) const fn nearbyint(value: f64) -> f64 {
    value.round_ties_even()
}

/// C `(float) value` for a `double`: round to nearest even, NaN stays NaN with its sign, and a
/// finite value too large for `float` becomes an infinity of the same sign.
pub(super) fn float_from_double(value: f64) -> f32 {
    match <f32 as ApproxFrom<f64, RoundToNearestEven>>::approx_from(value) {
        Ok(narrowed) => narrowed,
        Err(ConvError::NotANumber) => {
            if value.is_sign_negative() {
                -f32::NAN
            } else {
                f32::NAN
            }
        }
        Err(ConvError::PosOverflow) => f32::INFINITY,
        Err(ConvError::NegOverflow) => f32::NEG_INFINITY,
    }
}

#[cfg(test)]
mod tests {
    use super::{float_from_double, low_i8, low_i32, low_u32, nearbyint, reinterpret_u32};

    #[test]
    fn narrowing_keeps_the_low_bits() {
        assert_eq!(low_i32(0x1_0000_0001), 1);
        assert_eq!(low_i32(-1), -1);
        assert_eq!(low_i32(i64::from(i32::MAX) + 1), i32::MIN);
        assert_eq!(low_u32(-1), u32::MAX);
        assert_eq!(low_u32(0x1_ffff_fffe), 0xffff_fffe);
        assert_eq!(low_i8(128), -128);
        assert_eq!(low_i8(256), 0);
        assert_eq!(low_i8(-129), 127);
        assert_eq!(reinterpret_u32(-1), u32::MAX);
        assert_eq!(reinterpret_u32(5), 5);
    }

    #[test]
    fn nearbyint_rounds_halves_to_even() {
        assert_eq!(nearbyint(0.5).to_bits(), 0.0_f64.to_bits());
        assert_eq!(nearbyint(1.5).to_bits(), 2.0_f64.to_bits());
        assert_eq!(nearbyint(2.5).to_bits(), 2.0_f64.to_bits());
        assert_eq!(nearbyint(-0.5).to_bits(), (-0.0_f64).to_bits());
        assert_eq!(nearbyint(-1.5).to_bits(), (-2.0_f64).to_bits());
    }

    #[test]
    fn double_to_float_follows_the_hardware_conversion() {
        assert_eq!(float_from_double(1.5).to_bits(), 1.5_f32.to_bits());
        assert!(float_from_double(f64::NAN).is_nan());
        assert!(!float_from_double(f64::NAN).is_sign_negative());
        assert!(float_from_double(-f64::NAN).is_sign_negative());
        assert_eq!(float_from_double(1.0e300), f32::INFINITY);
        assert_eq!(float_from_double(-1.0e300), f32::NEG_INFINITY);
        assert_eq!(float_from_double(f64::INFINITY), f32::INFINITY);
        assert_eq!(float_from_double(1.0e-300).to_bits(), 0.0_f32.to_bits());
    }
}
