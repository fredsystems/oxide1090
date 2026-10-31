// Copyright (C) 2026 Fred Clausen
// SPDX-License-Identifier: GPL-3.0-or-later

//! Approximate, scheme-selected conversion between floats and integers,
//! and between differently sized floats.
//!
//! Unlike [`crate::ValueFrom`], these conversions are inherently lossy: a
//! float being converted to an integer must be rounded first, and which
//! rounding rule applies is picked by the `Scheme` type parameter (see
//! [`crate::RoundToNearest`] and its sibling markers). The conversion
//! still fails outright -- returning [`crate::ConvError`] -- when the
//! rounded value is NaN or does not fit in the destination type; the
//! range check happens *after* rounding, so a value that rounds into
//! range succeeds even if the unrounded value was technically out of
//! range.
//!
//! The implementations themselves live in `crate::float`, the crate's one
//! sanctioned `as`-cast site.

use crate::ConvError;
use crate::scheme::RoundToNearest;

/// Approximate, scheme-selected conversion from `Src` to `Self`.
///
/// `Scheme` defaults to [`RoundToNearest`] (ties away from zero, matching
/// C `round()`), so writing the trait path with `Scheme` elided --
/// `<i32 as ApproxFrom<f64>>::approx_from(x)`, or
/// [`crate::ConvUtil::approx_as`] -- picks that rounding; name a
/// different marker type (or call [`crate::ConvUtil::approx_as_by`]) to
/// pick another rule. Note that eliding `Scheme` only applies the default
/// when it is written as part of an explicit trait path or bound; a bare
/// `i32::approx_from(x)` call has no trait path to elide `Scheme` from,
/// so the compiler cannot infer it and the call will not compile.
///
/// Implemented for every float -> integer pair under all five schemes,
/// and for the integer -> float and `f64 -> f32` narrowing conversions
/// that are inherently approximate -- those only under
/// [`crate::RoundToNearestEven`] (see `crate::float`'s module docs for
/// why).
///
/// # Examples
///
/// ```
/// use oxide1090_conv::{ApproxFrom, ConvError, RoundDown};
///
/// assert_eq!(<i32 as ApproxFrom<f64>>::approx_from(2.7), Ok(3));
/// assert_eq!(<i32 as ApproxFrom<f64, RoundDown>>::approx_from(2.7), Ok(2));
/// assert_eq!(<i32 as ApproxFrom<f64>>::approx_from(f64::NAN), Err(ConvError::NotANumber));
/// ```
pub trait ApproxFrom<Src, Scheme = RoundToNearest>: Sized {
    /// Round `src` per `Scheme`, then convert, or report why it failed.
    ///
    /// # Errors
    ///
    /// Returns [`ConvError::NotANumber`] if `src` is NaN, or
    /// [`ConvError::NegOverflow`] / [`ConvError::PosOverflow`] if the
    /// rounded value does not fit in `Self`.
    fn approx_from(src: Src) -> Result<Self, ConvError>;
}

/// Approximate, scheme-selected conversion from `Self` into `Dst`, the
/// mirror of [`ApproxFrom`].
///
/// # Examples
///
/// ```
/// use oxide1090_conv::{ApproxInto, RoundUp};
///
/// let rounded: Result<i32, _> = ApproxInto::<i32, RoundUp>::approx_into(2.1_f64);
/// assert_eq!(rounded, Ok(3));
/// ```
pub trait ApproxInto<Dst, Scheme = RoundToNearest>: Sized {
    /// Round `self` per `Scheme`, then convert, or report why it failed.
    ///
    /// # Errors
    ///
    /// Returns [`ConvError::NotANumber`] if `self` is NaN, or
    /// [`ConvError::NegOverflow`] / [`ConvError::PosOverflow`] if the
    /// rounded value does not fit in `Dst`.
    fn approx_into(self) -> Result<Dst, ConvError>;
}

impl<Src, Dst, Scheme> ApproxInto<Dst, Scheme> for Src
where
    Dst: ApproxFrom<Src, Scheme>,
{
    #[inline]
    fn approx_into(self) -> Result<Dst, ConvError> {
        Dst::approx_from(self)
    }
}

#[cfg(test)]
mod tests {
    use super::{ApproxFrom, ApproxInto};
    use crate::{ConvError, RoundDown, RoundToNearest};

    #[test]
    fn default_scheme_is_round_to_nearest() {
        assert_eq!(<i32 as ApproxFrom<f64>>::approx_from(2.5), Ok(3));
        assert_eq!(
            <i32 as ApproxFrom<f64, RoundToNearest>>::approx_from(2.5),
            Ok(3)
        );
    }

    #[test]
    fn approx_into_mirrors_approx_from() {
        let rounded: Result<i32, ConvError> = ApproxInto::<i32, RoundDown>::approx_into(2.9_f64);
        assert_eq!(rounded, Ok(2));
    }
}
