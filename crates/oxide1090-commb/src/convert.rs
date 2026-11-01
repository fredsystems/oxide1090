// Copyright (C) 2026 Fred Clausen
// SPDX-License-Identifier: GPL-3.0-or-later

//! The numeric conversions the decoders share, each naming the C conversion
//! it stands for.
//!
//! Every value passed in is a bit-field of at most 12 bits (or a small
//! expression of them), so none of the failure cases of the underlying
//! `oxide1090-conv` conversions can occur; each helper maps its error to a
//! fixed fallback instead of panicking.

use oxide1090_conv::{ConvUtil, RoundToNearestEven};

/// A C `double` assigned to a `float`: narrowing to nearest-even.
///
/// Fails only for NaN or a finite value beyond `f32::MAX`; every call site
/// narrows a finite value of at most a few thousand, so the NaN fallback is
/// unreachable.
#[inline]
pub(crate) fn narrow(value: f64) -> f32 {
    value
        .approx_as_by::<f32, RoundToNearestEven>()
        .unwrap_or(f32::NAN)
}

/// A C `unsigned` converted to `float` (nearest-even; exact below 2^24).
///
/// Fails only past `f32::MAX`, which a `u32` never reaches.
#[inline]
pub(crate) fn float_from(value: u32) -> f32 {
    value
        .approx_as_by::<f32, RoundToNearestEven>()
        .unwrap_or(f32::NAN)
}

/// A C `unsigned` converted to `int`.
///
/// Every value is a bit-field of at most 12 bits, far below `i32::MAX`; the
/// saturating fallback is unreachable.
#[inline]
pub(crate) fn int_from(value: u32) -> i32 {
    value.value_as::<i32>().unwrap_or(i32::MAX)
}

/// A bit-field value used as an index. Callers pass at most six bits.
#[inline]
pub(crate) fn index(value: u32) -> usize {
    value.value_as::<usize>().unwrap_or(usize::MAX)
}

#[cfg(test)]
mod tests {
    use super::{float_from, index, int_from, narrow};

    #[test]
    fn narrow_rounds_to_nearest_even() {
        assert_eq!(narrow(0.1).to_bits(), 0.1_f32.to_bits());
        assert_eq!(narrow(1.0 / 3.0).to_bits(), (1.0_f32 / 3.0).to_bits());
        assert_eq!(narrow(-0.0).to_bits(), (-0.0_f32).to_bits());
    }

    #[test]
    fn small_integers_convert_exactly() {
        assert_eq!(float_from(2046).to_bits(), 2046.0_f32.to_bits());
        assert_eq!(int_from(2046), 2046);
        assert_eq!(index(63), 63);
    }
}
