// Copyright (C) 2026 Fred Clausen
// SPDX-License-Identifier: GPL-3.0-or-later

//! The workspace's one sanctioned `as`-cast site.
//!
//! Every numeric cast here is preceded by an explicit NaN check and a
//! range check against the destination type's *exact* bounds (see
//! [`FromRoundedFloat`]), so the final `as` cast can never silently
//! truncate, wrap, or lose a sign: by the time it runs, the value is
//! already known to fit. No other module in the workspace may add a
//! matching `#[expect]`; a second site is a sign the conversion belongs in
//! this crate instead of being re-implemented locally (see the
//! `oxide1090-numeric-conversions` skill).
//!
//! Integer -> float and `f64 -> f32` conversions here are implemented
//! only for the [`RoundToNearestEven`] scheme. Int -> float rounding has
//! no "ties away from zero" case to speak of: the hardware conversion
//! `as` performs is round-to-nearest with ties-to-even, which is exactly
//! what `RoundToNearestEven` names. Implementing the other four scheme
//! markers for these pairs would either duplicate that one behaviour
//! under a misleading name (claiming e.g. "ties away from zero" for a
//! conversion that never actually rounds that way) or require a
//! hand-rolled re-implementation of hardware float rounding this crate
//! has no reason to write. `crate::ConvUtil::approx_as`, which defaults
//! to [`crate::RoundToNearest`], therefore does not apply to these
//! pairs -- callers use `approx_as_by::<T, RoundToNearestEven>()`
//! instead.
#![expect(
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss,
    reason = "range-checked above; this module is the workspace's only sanctioned as-cast site"
)]

use crate::approx::ApproxFrom;
use crate::error::ConvError;
use crate::scheme::{RoundDown, RoundToNearest, RoundToNearestEven, RoundToZero, RoundUp};

/// Rounds a value of float type `F` toward an integer, per the scheme
/// implementing this trait.
trait Round<F> {
    /// Round `value` toward an integer, per `Self`'s scheme.
    fn round_value(value: F) -> F;
}

/// Implements [`Round`] for `$Scheme` over both `f32` and `f64`, via the
/// named `std` rounding method.
macro_rules! impl_round {
    ($Scheme:ty, $method:ident) => {
        impl Round<f32> for $Scheme {
            #[inline]
            fn round_value(value: f32) -> f32 {
                value.$method()
            }
        }

        impl Round<f64> for $Scheme {
            #[inline]
            fn round_value(value: f64) -> f64 {
                value.$method()
            }
        }
    };
}

impl_round!(RoundToNearest, round);
impl_round!(RoundToNearestEven, round_ties_even);
impl_round!(RoundToZero, trunc);
impl_round!(RoundDown, floor);
impl_round!(RoundUp, ceil);

/// The exact `f64` range a type's values occupy, and the final (already
/// range-checked) cast from a rounded float into that type.
///
/// Bounds are literal constants rather than `Self::MIN as f64` /
/// `Self::MAX as f64`: casting `MAX` would round *up* to the next
/// representable `f64` for every type wider than 24 (`f32`) or 53 (`f64`)
/// significant bits, which is exactly wrong for a range check. The
/// literals below are each a power of two (or zero), which every `f64`
/// represents exactly regardless of magnitude, so the comparison in
/// [`ApproxFrom::approx_from`] below is exact at the boundary.
trait FromRoundedFloat: Sized {
    /// Inclusive lower bound, exact in `f64`.
    const LOWER: f64;
    /// Exclusive upper bound, exact in `f64`.
    const UPPER: f64;

    /// Cast an already-rounded, already-range-checked `f64` into `Self`.
    fn cast_from_f64(value: f64) -> Self;

    /// Cast an already-rounded, already-range-checked `f32` into `Self`.
    fn cast_from_f32(value: f32) -> Self;
}

/// Implements [`FromRoundedFloat`] for `$Dst`, with the given exact
/// bounds.
macro_rules! impl_from_rounded_float {
    ($Dst:ty, $lower:expr, $upper:expr) => {
        impl FromRoundedFloat for $Dst {
            const LOWER: f64 = $lower;
            const UPPER: f64 = $upper;

            #[inline]
            fn cast_from_f64(value: f64) -> Self {
                value as $Dst
            }

            #[inline]
            fn cast_from_f32(value: f32) -> Self {
                value as $Dst
            }
        }
    };
}

impl_from_rounded_float!(i8, -128.0, 128.0);
impl_from_rounded_float!(u8, 0.0, 256.0);
impl_from_rounded_float!(i16, -32_768.0, 32_768.0);
impl_from_rounded_float!(u16, 0.0, 65_536.0);
impl_from_rounded_float!(i32, -2_147_483_648.0, 2_147_483_648.0);
impl_from_rounded_float!(u32, 0.0, 4_294_967_296.0);
impl_from_rounded_float!(
    i64,
    -9_223_372_036_854_775_808.0,
    9_223_372_036_854_775_808.0
);
impl_from_rounded_float!(u64, 0.0, 18_446_744_073_709_551_616.0);
impl_from_rounded_float!(
    i128,
    -170_141_183_460_469_231_731_687_303_715_884_105_728.0,
    170_141_183_460_469_231_731_687_303_715_884_105_728.0
);
impl_from_rounded_float!(
    u128,
    0.0,
    340_282_366_920_938_463_463_374_607_431_768_211_456.0
);

// `isize`/`usize` share `i64`/`u64`'s bounds: this workspace targets only
// 64-bit platforms (x86_64, aarch64; see `Documents/MASTER_PLAN.md`). The
// assertions make that assumption loud instead of silently wrong if a
// 32-bit target is ever added.
const _: () = assert!(
    isize::BITS == 64,
    "oxide1090-conv assumes isize is 64 bits; this workspace targets only 64-bit platforms"
);
const _: () = assert!(
    usize::BITS == 64,
    "oxide1090-conv assumes usize is 64 bits; this workspace targets only 64-bit platforms"
);

impl_from_rounded_float!(
    isize,
    -9_223_372_036_854_775_808.0,
    9_223_372_036_854_775_808.0
);
impl_from_rounded_float!(usize, 0.0, 18_446_744_073_709_551_616.0);

impl<Dst, Scheme> ApproxFrom<f64, Scheme> for Dst
where
    Dst: FromRoundedFloat,
    Scheme: Round<f64>,
{
    #[inline]
    fn approx_from(src: f64) -> Result<Self, ConvError> {
        if src.is_nan() {
            return Err(ConvError::NotANumber);
        }
        let rounded = Scheme::round_value(src);
        if rounded < Dst::LOWER {
            return Err(ConvError::NegOverflow);
        }
        if rounded >= Dst::UPPER {
            return Err(ConvError::PosOverflow);
        }
        Ok(Dst::cast_from_f64(rounded))
    }
}

impl<Dst, Scheme> ApproxFrom<f32, Scheme> for Dst
where
    Dst: FromRoundedFloat,
    Scheme: Round<f32>,
{
    #[inline]
    fn approx_from(src: f32) -> Result<Self, ConvError> {
        if src.is_nan() {
            return Err(ConvError::NotANumber);
        }
        let rounded = Scheme::round_value(src);
        // Widen losslessly to `f64` so the range check runs against the
        // exact `f64` bounds above, even for a `Dst` (e.g. `u128`) whose
        // range `f32`'s 24-bit mantissa cannot represent precisely.
        let rounded_f64 = f64::from(rounded);
        if rounded_f64 < Dst::LOWER {
            return Err(ConvError::NegOverflow);
        }
        if rounded_f64 >= Dst::UPPER {
            return Err(ConvError::PosOverflow);
        }
        Ok(Dst::cast_from_f32(rounded))
    }
}

/// Reports overflow for an integer -> float conversion that rounded to
/// infinity (the source's magnitude exceeded the float type's finite
/// range), or passes a finite result through unchanged.
#[inline]
const fn finite_or_overflow_f32(value: f32) -> Result<f32, ConvError> {
    if value.is_infinite() {
        Err(if value.is_sign_negative() {
            ConvError::NegOverflow
        } else {
            ConvError::PosOverflow
        })
    } else {
        Ok(value)
    }
}

/// `f64` counterpart of [`finite_or_overflow_f32`].
#[inline]
const fn finite_or_overflow_f64(value: f64) -> Result<f64, ConvError> {
    if value.is_infinite() {
        Err(if value.is_sign_negative() {
            ConvError::NegOverflow
        } else {
            ConvError::PosOverflow
        })
    } else {
        Ok(value)
    }
}

/// Implements the wide-integer -> float [`ApproxFrom`] conversions for a
/// single destination float type, scheme [`RoundToNearestEven`] only (see
/// this module's docs for why).
macro_rules! impl_approx_from_int_to_float {
    ($Dst:ty, $finish:ident, [$($Src:ty),+ $(,)?]) => {
        $(
            impl ApproxFrom<$Src, RoundToNearestEven> for $Dst {
                #[inline]
                fn approx_from(src: $Src) -> Result<Self, ConvError> {
                    $finish(src as $Dst)
                }
            }
        )+
    };
}

impl_approx_from_int_to_float!(
    f32,
    finite_or_overflow_f32,
    [u32, i32, u64, i64, u128, i128, usize, isize]
);
impl_approx_from_int_to_float!(
    f64,
    finite_or_overflow_f64,
    [u64, i64, u128, i128, usize, isize]
);

/// `f64 -> f32`, scheme [`RoundToNearestEven`] only (see this module's
/// docs for why only this scheme is implemented for the float-involving
/// approximate conversions). NaN reports [`ConvError::NotANumber`];
/// infinities already present in `src` pass through unchanged (narrowing
/// `+-inf` to `f32` is exact, not an overflow); a *finite* source that
/// rounds to infinity reports [`ConvError::NegOverflow`] /
/// [`ConvError::PosOverflow`].
impl ApproxFrom<f64, RoundToNearestEven> for f32 {
    #[inline]
    fn approx_from(src: f64) -> Result<Self, ConvError> {
        if src.is_nan() {
            return Err(ConvError::NotANumber);
        }
        let narrowed = src as Self;
        if narrowed.is_infinite() && src.is_finite() {
            return Err(if narrowed.is_sign_negative() {
                ConvError::NegOverflow
            } else {
                ConvError::PosOverflow
            });
        }
        Ok(narrowed)
    }
}

#[cfg(test)]
mod tests {
    use crate::{
        ApproxFrom, ConvError, RoundDown, RoundToNearest, RoundToNearestEven, RoundToZero, RoundUp,
    };

    #[test]
    fn every_scheme_handles_ties_as_documented() {
        // (value, nearest, nearest_even, to_zero, down, up)
        let cases: &[(f64, i32, i32, i32, i32, i32)] = &[
            (0.5, 1, 0, 0, 0, 1),
            (-0.5, -1, 0, 0, -1, 0),
            (1.5, 2, 2, 1, 1, 2),
            (-1.5, -2, -2, -1, -2, -1),
            (2.5, 3, 2, 2, 2, 3),
            (-2.5, -3, -2, -2, -3, -2),
        ];

        for &(value, nearest, nearest_even, to_zero, down, up) in cases {
            assert_eq!(
                <i32 as ApproxFrom<f64, RoundToNearest>>::approx_from(value),
                Ok(nearest),
                "RoundToNearest({value})"
            );
            assert_eq!(
                <i32 as ApproxFrom<f64, RoundToNearestEven>>::approx_from(value),
                Ok(nearest_even),
                "RoundToNearestEven({value})"
            );
            assert_eq!(
                <i32 as ApproxFrom<f64, RoundToZero>>::approx_from(value),
                Ok(to_zero),
                "RoundToZero({value})"
            );
            assert_eq!(
                <i32 as ApproxFrom<f64, RoundDown>>::approx_from(value),
                Ok(down),
                "RoundDown({value})"
            );
            assert_eq!(
                <i32 as ApproxFrom<f64, RoundUp>>::approx_from(value),
                Ok(up),
                "RoundUp({value})"
            );
        }
    }

    #[test]
    fn ties_match_across_f32_and_f64() {
        assert_eq!(
            <i32 as ApproxFrom<f32, RoundToNearest>>::approx_from(2.5_f32),
            Ok(3)
        );
        assert_eq!(
            <i32 as ApproxFrom<f32, RoundToNearestEven>>::approx_from(2.5_f32),
            Ok(2)
        );
    }

    macro_rules! small_type_bounds_test {
        ($name:ident, $Dst:ty) => {
            #[test]
            fn $name() {
                let min = f64::from(<$Dst>::MIN);
                let max = f64::from(<$Dst>::MAX);
                assert_eq!(
                    <$Dst as ApproxFrom<f64, RoundToNearest>>::approx_from(min),
                    Ok(<$Dst>::MIN)
                );
                assert_eq!(
                    <$Dst as ApproxFrom<f64, RoundToNearest>>::approx_from(min - 1.0),
                    Err(ConvError::NegOverflow)
                );
                assert_eq!(
                    <$Dst as ApproxFrom<f64, RoundToNearest>>::approx_from(max),
                    Ok(<$Dst>::MAX)
                );
                assert_eq!(
                    <$Dst as ApproxFrom<f64, RoundToNearest>>::approx_from(max + 1.0),
                    Err(ConvError::PosOverflow)
                );
            }
        };
    }

    small_type_bounds_test!(i8_bounds_and_one_past, i8);
    small_type_bounds_test!(u8_bounds_and_one_past, u8);
    small_type_bounds_test!(i16_bounds_and_one_past, i16);
    small_type_bounds_test!(u16_bounds_and_one_past, u16);
    small_type_bounds_test!(i32_bounds_and_one_past, i32);
    small_type_bounds_test!(u32_bounds_and_one_past, u32);

    /// For types whose `MAX` is not exactly representable as an `f64`
    /// (`i64`/`u64`/`i128`/`u128`/`isize`/`usize`), the bound actually
    /// enforced is the exact power-of-two `UPPER`/`LOWER` the
    /// implementation compares against, not the type's `MAX`/`MIN`
    /// constant. `step` is one `f64` ULP at that magnitude, so `upper -
    /// step` is guaranteed representable and strictly less than `upper`.
    macro_rules! wide_type_bounds_test {
        ($name:ident, $Dst:ty, $lower:expr, $upper:expr, $step:expr) => {
            #[test]
            fn $name() {
                let lower: f64 = $lower;
                let upper: f64 = $upper;
                let step: f64 = $step;

                assert_eq!(
                    <$Dst as ApproxFrom<f64, RoundToNearest>>::approx_from(lower),
                    Ok(<$Dst>::MIN)
                );
                assert_eq!(
                    <$Dst as ApproxFrom<f64, RoundToNearest>>::approx_from(lower - step),
                    Err(ConvError::NegOverflow)
                );
                assert!(
                    <$Dst as ApproxFrom<f64, RoundToNearest>>::approx_from(upper - step).is_ok()
                );
                assert_eq!(
                    <$Dst as ApproxFrom<f64, RoundToNearest>>::approx_from(upper),
                    Err(ConvError::PosOverflow)
                );
            }
        };
    }

    wide_type_bounds_test!(
        i64_bounds_and_one_past,
        i64,
        -(2.0_f64.powi(63)),
        2.0_f64.powi(63),
        2.0_f64.powi(11)
    );
    wide_type_bounds_test!(
        u64_bounds_and_one_past,
        u64,
        0.0,
        2.0_f64.powi(64),
        2.0_f64.powi(12)
    );
    wide_type_bounds_test!(
        isize_bounds_and_one_past,
        isize,
        -(2.0_f64.powi(63)),
        2.0_f64.powi(63),
        2.0_f64.powi(11)
    );
    wide_type_bounds_test!(
        usize_bounds_and_one_past,
        usize,
        0.0,
        2.0_f64.powi(64),
        2.0_f64.powi(12)
    );
    wide_type_bounds_test!(
        i128_bounds_and_one_past,
        i128,
        -(2.0_f64.powi(127)),
        2.0_f64.powi(127),
        2.0_f64.powi(75)
    );
    wide_type_bounds_test!(
        u128_bounds_and_one_past,
        u128,
        0.0,
        2.0_f64.powi(128),
        2.0_f64.powi(76)
    );

    #[test]
    fn nan_is_rejected_regardless_of_scheme() {
        assert_eq!(
            <i32 as ApproxFrom<f64, RoundToNearest>>::approx_from(f64::NAN),
            Err(ConvError::NotANumber)
        );
        assert_eq!(
            <u8 as ApproxFrom<f32, RoundDown>>::approx_from(f32::NAN),
            Err(ConvError::NotANumber)
        );
    }

    #[test]
    fn infinities_overflow_float_to_int() {
        assert_eq!(
            <i32 as ApproxFrom<f64, RoundToNearest>>::approx_from(f64::INFINITY),
            Err(ConvError::PosOverflow)
        );
        assert_eq!(
            <i32 as ApproxFrom<f64, RoundToNearest>>::approx_from(f64::NEG_INFINITY),
            Err(ConvError::NegOverflow)
        );
        assert_eq!(
            <u64 as ApproxFrom<f32, RoundToNearest>>::approx_from(f32::NEG_INFINITY),
            Err(ConvError::NegOverflow)
        );
    }

    #[test]
    fn negative_zero_converts_to_zero() {
        assert_eq!(
            <u8 as ApproxFrom<f64, RoundToNearest>>::approx_from(-0.0_f64),
            Ok(0)
        );
        assert_eq!(
            <i32 as ApproxFrom<f64, RoundToNearestEven>>::approx_from(-0.0_f64),
            Ok(0)
        );
        assert_eq!(
            <i32 as ApproxFrom<f64, RoundDown>>::approx_from(-0.0_f64),
            Ok(0)
        );
        assert_eq!(
            <i32 as ApproxFrom<f64, RoundUp>>::approx_from(-0.0_f64),
            Ok(0)
        );
    }

    #[test]
    fn wide_integer_to_float_is_exact_for_small_values() {
        assert_eq!(
            <f32 as ApproxFrom<u32, RoundToNearestEven>>::approx_from(10),
            Ok(10.0)
        );
        assert_eq!(
            <f32 as ApproxFrom<i32, RoundToNearestEven>>::approx_from(-10),
            Ok(-10.0)
        );
        assert_eq!(
            <f64 as ApproxFrom<u64, RoundToNearestEven>>::approx_from(10),
            Ok(10.0)
        );
        assert_eq!(
            <f64 as ApproxFrom<i64, RoundToNearestEven>>::approx_from(-10),
            Ok(-10.0)
        );
        assert_eq!(
            <f32 as ApproxFrom<usize, RoundToNearestEven>>::approx_from(10),
            Ok(10.0)
        );
        assert_eq!(
            <f64 as ApproxFrom<isize, RoundToNearestEven>>::approx_from(-10),
            Ok(-10.0)
        );
        assert_eq!(
            <f32 as ApproxFrom<i128, RoundToNearestEven>>::approx_from(i128::MIN),
            Ok(i128::MIN as f32)
        );
    }

    #[test]
    fn u128_max_overflows_f32_but_not_f64() {
        assert_eq!(
            <f32 as ApproxFrom<u128, RoundToNearestEven>>::approx_from(u128::MAX),
            Err(ConvError::PosOverflow)
        );
        assert!(<f64 as ApproxFrom<u128, RoundToNearestEven>>::approx_from(u128::MAX).is_ok());
    }

    #[test]
    fn f64_to_f32_narrows_finite_values() {
        assert_eq!(
            <f32 as ApproxFrom<f64, RoundToNearestEven>>::approx_from(1.5_f64),
            Ok(1.5_f32)
        );
        assert_eq!(
            <f32 as ApproxFrom<f64, RoundToNearestEven>>::approx_from(-0.0_f64),
            Ok(-0.0_f32)
        );
    }

    #[test]
    fn f64_to_f32_reports_nan() {
        assert_eq!(
            <f32 as ApproxFrom<f64, RoundToNearestEven>>::approx_from(f64::NAN),
            Err(ConvError::NotANumber)
        );
    }

    #[test]
    fn f64_to_f32_infinities_pass_through() {
        let positive = <f32 as ApproxFrom<f64, RoundToNearestEven>>::approx_from(f64::INFINITY)
            .expect("source infinity passes through, not an overflow");
        assert!(positive.is_infinite() && positive.is_sign_positive());

        let negative = <f32 as ApproxFrom<f64, RoundToNearestEven>>::approx_from(f64::NEG_INFINITY)
            .expect("source infinity passes through, not an overflow");
        assert!(negative.is_infinite() && negative.is_sign_negative());
    }

    #[test]
    fn f64_to_f32_finite_overflow_is_reported() {
        assert_eq!(
            <f32 as ApproxFrom<f64, RoundToNearestEven>>::approx_from(f64::MAX),
            Err(ConvError::PosOverflow)
        );
        assert_eq!(
            <f32 as ApproxFrom<f64, RoundToNearestEven>>::approx_from(-f64::MAX),
            Err(ConvError::NegOverflow)
        );
    }
}
