// Copyright (C) 2026 Fred Clausen
// SPDX-License-Identifier: GPL-3.0-or-later

//! Extension trait for conversions chained inline at a call site, without
//! naming [`crate::ValueFrom`] / [`crate::ApproxFrom`] directly.

use crate::approx::ApproxFrom;
use crate::error::ConvError;
use crate::scheme::RoundToNearest;
use crate::value::ValueFrom;

/// Inline numeric-conversion helpers, blanket-implemented for every type.
///
/// These exist purely for call-site ergonomics: `x.value_as::<T>()` reads
/// left-to-right at the point of use, instead of `T::value_from(x)`
/// putting the destination type first.
///
/// # Examples
///
/// ```
/// use oxide1090_conv::{ConvUtil, RoundDown};
///
/// let widened: i64 = 10_u8.value_as().expect("u8 always fits in i64");
/// assert_eq!(widened, 10);
///
/// let rounded: i32 = 2.9_f64.approx_as().expect("in range");
/// assert_eq!(rounded, 3);
///
/// let truncated: i32 = 2.9_f64.approx_as_by::<i32, RoundDown>().expect("in range");
/// assert_eq!(truncated, 2);
/// ```
pub trait ConvUtil: Sized {
    /// Checked conversion to `T`. Equivalent to
    /// [`ValueFrom::value_from`](crate::ValueFrom::value_from).
    ///
    /// # Errors
    ///
    /// Returns [`ConvError::NegOverflow`] / [`ConvError::PosOverflow`]
    /// when `self` does not fit in `T`.
    fn value_as<T>(self) -> Result<T, ConvError>
    where
        T: ValueFrom<Self>;

    /// Approximate conversion to `T`, rounding ties away from zero
    /// ([`RoundToNearest`], matching C `round()`). Use
    /// [`Self::approx_as_by`] to name a different rounding scheme.
    ///
    /// # Errors
    ///
    /// Returns [`ConvError::NotANumber`] if `self` is NaN, or
    /// [`ConvError::NegOverflow`] / [`ConvError::PosOverflow`] if the
    /// rounded value does not fit in `T`.
    fn approx_as<T>(self) -> Result<T, ConvError>
    where
        T: ApproxFrom<Self, RoundToNearest>;

    /// Approximate conversion to `T` using an explicit rounding scheme
    /// `S` (see `crate::scheme`).
    ///
    /// # Errors
    ///
    /// Returns [`ConvError::NotANumber`] if `self` is NaN, or
    /// [`ConvError::NegOverflow`] / [`ConvError::PosOverflow`] if the
    /// rounded value does not fit in `T`.
    fn approx_as_by<T, S>(self) -> Result<T, ConvError>
    where
        T: ApproxFrom<Self, S>;
}

impl<Src> ConvUtil for Src {
    #[inline]
    fn value_as<T>(self) -> Result<T, ConvError>
    where
        T: ValueFrom<Self>,
    {
        T::value_from(self)
    }

    #[inline]
    fn approx_as<T>(self) -> Result<T, ConvError>
    where
        T: ApproxFrom<Self, RoundToNearest>,
    {
        T::approx_from(self)
    }

    #[inline]
    fn approx_as_by<T, S>(self) -> Result<T, ConvError>
    where
        T: ApproxFrom<Self, S>,
    {
        T::approx_from(self)
    }
}

#[cfg(test)]
mod tests {
    use super::ConvUtil;
    use crate::{ConvError, RoundDown, RoundUp};

    #[test]
    fn value_as_delegates_to_value_from() {
        let widened: Result<i64, ConvError> = 10_u8.value_as();
        assert_eq!(widened, Ok(10));
        let narrowed: Result<u8, ConvError> = 1000_i32.value_as();
        assert_eq!(narrowed, Err(ConvError::PosOverflow));
    }

    #[test]
    fn approx_as_defaults_to_round_to_nearest() {
        let rounded: Result<i32, ConvError> = 2.5_f64.approx_as();
        assert_eq!(rounded, Ok(3));
    }

    #[test]
    fn approx_as_by_uses_the_named_scheme() {
        let down: Result<i32, ConvError> = 2.9_f64.approx_as_by::<i32, RoundDown>();
        assert_eq!(down, Ok(2));
        let up: Result<i32, ConvError> = 2.1_f64.approx_as_by::<i32, RoundUp>();
        assert_eq!(up, Ok(3));
    }
}
