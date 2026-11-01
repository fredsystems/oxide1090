// Copyright (C) 2026 Fred Clausen
// SPDX-License-Identifier: GPL-3.0-or-later

//! C float-to-integer casts as the reference is built for.
//!
//! C leaves `(int) x` undefined when `x` is NaN or out of range; the
//! reference build gives whatever the target's conversion instruction
//! gives. These functions reproduce that on both supported targets.

use oxide1090_conv::{ConvUtil, RoundToZero};

#[cfg(not(any(target_arch = "x86_64", target_arch = "aarch64")))]
compile_error!("oxide1090-cparse reproduces float-to-integer casts for x86_64 and aarch64 only");

/// C `(int) value`: truncates toward zero.
///
/// NaN and values outside `i32` are undefined behaviour in C; this gives the
/// result of the reference build on the current target. On `x86_64`
/// (`cvttsd2si`) every such input gives the "integer indefinite" value,
/// `i32::MIN`. On `aarch64` (`fcvtzs`) values saturate to `i32::MIN` /
/// `i32::MAX` and NaN becomes 0.
///
/// # Examples
///
/// ```
/// use oxide1090_cparse::c_double_to_i32_trunc;
///
/// assert_eq!(c_double_to_i32_trunc(-2.9), -2);
/// assert_eq!(c_double_to_i32_trunc(2_147_483_647.9), i32::MAX);
/// ```
#[cfg(target_arch = "x86_64")]
#[must_use]
pub fn c_double_to_i32_trunc(value: f64) -> i32 {
    value.approx_as_by::<i32, RoundToZero>().unwrap_or(i32::MIN)
}

/// C `(long) value` on LP64: truncates toward zero. NaN and out-of-range
/// inputs behave as in [`c_double_to_i32_trunc`], with `i64` limits.
#[cfg(target_arch = "x86_64")]
#[must_use]
pub fn c_double_to_i64_trunc(value: f64) -> i64 {
    value.approx_as_by::<i64, RoundToZero>().unwrap_or(i64::MIN)
}

/// C `(int) value`: truncates toward zero.
///
/// NaN and values outside `i32` are undefined behaviour in C; this gives the
/// result of the reference build on the current target. On `x86_64`
/// (`cvttsd2si`) every such input gives the "integer indefinite" value,
/// `i32::MIN`. On `aarch64` (`fcvtzs`) values saturate to `i32::MIN` /
/// `i32::MAX` and NaN becomes 0.
///
/// # Examples
///
/// ```
/// use oxide1090_cparse::c_double_to_i32_trunc;
///
/// assert_eq!(c_double_to_i32_trunc(-2.9), -2);
/// assert_eq!(c_double_to_i32_trunc(2_147_483_647.9), i32::MAX);
/// ```
#[cfg(target_arch = "aarch64")]
#[must_use]
pub fn c_double_to_i32_trunc(value: f64) -> i32 {
    use oxide1090_conv::ConvError;

    value
        .approx_as_by::<i32, RoundToZero>()
        .unwrap_or_else(|error| match error {
            ConvError::NegOverflow => i32::MIN,
            ConvError::PosOverflow => i32::MAX,
            ConvError::NotANumber => 0,
        })
}

/// C `(long) value` on LP64: truncates toward zero. NaN and out-of-range
/// inputs behave as in [`c_double_to_i32_trunc`], with `i64` limits.
#[cfg(target_arch = "aarch64")]
#[must_use]
pub fn c_double_to_i64_trunc(value: f64) -> i64 {
    use oxide1090_conv::ConvError;

    value
        .approx_as_by::<i64, RoundToZero>()
        .unwrap_or_else(|error| match error {
            ConvError::NegOverflow => i64::MIN,
            ConvError::PosOverflow => i64::MAX,
            ConvError::NotANumber => 0,
        })
}

#[cfg(test)]
mod tests {
    use super::{c_double_to_i32_trunc, c_double_to_i64_trunc};

    #[test]
    fn in_range_values_truncate_toward_zero() {
        assert_eq!(c_double_to_i32_trunc(2.9), 2);
        assert_eq!(c_double_to_i32_trunc(-2.9), -2);
        assert_eq!(c_double_to_i32_trunc(-0.9), 0);
        assert_eq!(c_double_to_i32_trunc(-2_147_483_648.9), i32::MIN);
        assert_eq!(c_double_to_i32_trunc(2_147_483_647.9), i32::MAX);
        assert_eq!(c_double_to_i64_trunc(-9.5), -9);
        assert_eq!(
            c_double_to_i64_trunc(9_007_199_254_740_993.0),
            9_007_199_254_740_992
        );
        assert_eq!(
            c_double_to_i64_trunc(-9_223_372_036_854_775_808.0),
            i64::MIN
        );
    }

    #[cfg(target_arch = "x86_64")]
    #[test]
    fn out_of_range_and_nan_give_min_on_x86_64() {
        for value in [
            f64::NAN,
            f64::INFINITY,
            f64::NEG_INFINITY,
            2_147_483_648.0,
            -2_147_483_649.0,
            1e30,
        ] {
            assert_eq!(c_double_to_i32_trunc(value), i32::MIN, "{value}");
        }
        for value in [
            f64::NAN,
            f64::INFINITY,
            f64::NEG_INFINITY,
            9_223_372_036_854_775_808.0,
            -1e30,
        ] {
            assert_eq!(c_double_to_i64_trunc(value), i64::MIN, "{value}");
        }
    }

    #[cfg(target_arch = "aarch64")]
    #[test]
    fn out_of_range_saturates_and_nan_is_zero_on_aarch64() {
        assert_eq!(c_double_to_i32_trunc(f64::NAN), 0);
        assert_eq!(c_double_to_i32_trunc(f64::INFINITY), i32::MAX);
        assert_eq!(c_double_to_i32_trunc(-1e30), i32::MIN);
        assert_eq!(c_double_to_i64_trunc(f64::NAN), 0);
        assert_eq!(c_double_to_i64_trunc(9_223_372_036_854_775_808.0), i64::MAX);
        assert_eq!(c_double_to_i64_trunc(f64::NEG_INFINITY), i64::MIN);
    }
}
