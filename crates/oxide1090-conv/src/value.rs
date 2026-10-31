// Copyright (C) 2026 Fred Clausen
// SPDX-License-Identifier: GPL-3.0-or-later

//! Checked, lossless-or-error conversion between primitive integer types,
//! and the handful of integer -> float conversions that happen to be
//! exact.

use crate::error::ConvError;

/// Checked conversion from `Src` to `Self`.
///
/// Every integer-to-integer pair this crate supports goes through
/// [`TryFrom`] under the hood; a conversion that does not fit returns
/// [`ConvError::NegOverflow`] or [`ConvError::PosOverflow`] depending on
/// which bound the source value crossed. Integer -> float conversions are
/// implemented only where the source type's full range is exactly
/// representable in the destination float type (`u8`/`u16`/`i8`/`i16` ->
/// `f32`; those four plus `u32`/`i32` -> `f64`), so `Ok` is infallible for
/// those pairs -- but the signature stays uniform with the integer pairs
/// so generic code does not need to special-case floats.
///
/// # Examples
///
/// ```
/// use oxide1090_conv::{ConvError, ValueFrom};
///
/// assert_eq!(i32::value_from(10_u8), Ok(10_i32));
/// assert_eq!(u8::value_from(-1_i32), Err(ConvError::NegOverflow));
/// assert_eq!(u8::value_from(1000_i32), Err(ConvError::PosOverflow));
/// assert_eq!(f64::value_from(10_u8), Ok(10.0_f64));
/// ```
pub trait ValueFrom<Src>: Sized {
    /// Convert `src` to `Self`, or report which bound it crossed.
    ///
    /// # Errors
    ///
    /// Returns [`ConvError::NegOverflow`] or [`ConvError::PosOverflow`]
    /// when `src` does not fit in `Self`.
    fn value_from(src: Src) -> Result<Self, ConvError>;
}

/// Checked conversion from `Self` into `Dst`, the mirror of [`ValueFrom`].
///
/// Blanket-implemented for every `Src` that has a `Dst: ValueFrom<Src>`
/// impl, so callers write `value_into()` at the use site without naming
/// the destination type twice.
///
/// # Examples
///
/// ```
/// use oxide1090_conv::ValueInto;
///
/// let widened: Result<i32, _> = 10_u8.value_into();
/// assert_eq!(widened, Ok(10));
/// ```
pub trait ValueInto<Dst>: Sized {
    /// Convert `self` to `Dst`, or report which bound it crossed.
    ///
    /// # Errors
    ///
    /// Returns [`ConvError::NegOverflow`] or [`ConvError::PosOverflow`]
    /// when `self` does not fit in `Dst`.
    fn value_into(self) -> Result<Dst, ConvError>;
}

impl<Src, Dst> ValueInto<Dst> for Src
where
    Dst: ValueFrom<Src>,
{
    #[inline]
    fn value_into(self) -> Result<Dst, ConvError> {
        Dst::value_from(self)
    }
}

/// Implements `ValueFrom<$Src>` for every `$Dst` via `TryFrom`, reporting
/// [`ConvError::PosOverflow`] on failure -- used for sources that cannot
/// be negative, so the only way to not fit is to be too large.
macro_rules! value_from_unsigned_src {
    ($Src:ty => $($Dst:ty),+ $(,)?) => {
        $(
            impl ValueFrom<$Src> for $Dst {
                #[inline]
                fn value_from(src: $Src) -> Result<Self, ConvError> {
                    Self::try_from(src).map_err(|_err| ConvError::PosOverflow)
                }
            }
        )+
    };
}

/// Implements `ValueFrom<$Src>` for every `$Dst` via `TryFrom`, choosing
/// [`ConvError::NegOverflow`] or [`ConvError::PosOverflow`] on failure by
/// the sign of the source value.
macro_rules! value_from_signed_src {
    ($Src:ty => $($Dst:ty),+ $(,)?) => {
        $(
            impl ValueFrom<$Src> for $Dst {
                #[inline]
                fn value_from(src: $Src) -> Result<Self, ConvError> {
                    Self::try_from(src).map_err(|_err| {
                        if src.is_negative() {
                            ConvError::NegOverflow
                        } else {
                            ConvError::PosOverflow
                        }
                    })
                }
            }
        )+
    };
}

value_from_unsigned_src!(u8 => u8, u16, u32, u64, u128, usize, i8, i16, i32, i64, i128, isize);
value_from_unsigned_src!(u16 => u8, u16, u32, u64, u128, usize, i8, i16, i32, i64, i128, isize);
value_from_unsigned_src!(u32 => u8, u16, u32, u64, u128, usize, i8, i16, i32, i64, i128, isize);
value_from_unsigned_src!(u64 => u8, u16, u32, u64, u128, usize, i8, i16, i32, i64, i128, isize);
value_from_unsigned_src!(u128 => u8, u16, u32, u64, u128, usize, i8, i16, i32, i64, i128, isize);
value_from_unsigned_src!(usize => u8, u16, u32, u64, u128, usize, i8, i16, i32, i64, i128, isize);

value_from_signed_src!(i8 => u8, u16, u32, u64, u128, usize, i8, i16, i32, i64, i128, isize);
value_from_signed_src!(i16 => u8, u16, u32, u64, u128, usize, i8, i16, i32, i64, i128, isize);
value_from_signed_src!(i32 => u8, u16, u32, u64, u128, usize, i8, i16, i32, i64, i128, isize);
value_from_signed_src!(i64 => u8, u16, u32, u64, u128, usize, i8, i16, i32, i64, i128, isize);
value_from_signed_src!(i128 => u8, u16, u32, u64, u128, usize, i8, i16, i32, i64, i128, isize);
value_from_signed_src!(isize => u8, u16, u32, u64, u128, usize, i8, i16, i32, i64, i128, isize);

/// Implements `ValueFrom<$Src>` for `$Dst` via the exact (lossless)
/// `From` conversion the standard library already provides for this pair.
macro_rules! value_from_exact_float {
    ($Src:ty => $Dst:ty) => {
        impl ValueFrom<$Src> for $Dst {
            #[inline]
            fn value_from(src: $Src) -> Result<Self, ConvError> {
                Ok(Self::from(src))
            }
        }
    };
}

value_from_exact_float!(u8 => f32);
value_from_exact_float!(u16 => f32);
value_from_exact_float!(i8 => f32);
value_from_exact_float!(i16 => f32);

value_from_exact_float!(u8 => f64);
value_from_exact_float!(u16 => f64);
value_from_exact_float!(u32 => f64);
value_from_exact_float!(i8 => f64);
value_from_exact_float!(i16 => f64);
value_from_exact_float!(i32 => f64);

#[cfg(test)]
mod tests {
    use super::{ValueFrom, ValueInto};
    use crate::ConvError;

    #[test]
    fn widening_integer_conversions_are_lossless() {
        assert_eq!(i32::value_from(10_u8), Ok(10_i32));
        assert_eq!(u64::value_from(10_u8), Ok(10_u64));
        assert_eq!(i128::value_from(i64::MIN), Ok(i128::from(i64::MIN)));
    }

    #[test]
    fn narrowing_integer_conversions_report_the_crossed_bound() {
        assert_eq!(u8::value_from(-1_i32), Err(ConvError::NegOverflow));
        assert_eq!(u8::value_from(1000_i32), Err(ConvError::PosOverflow));
        assert_eq!(i8::value_from(1000_u32), Err(ConvError::PosOverflow));
        assert_eq!(i8::value_from(u32::MAX), Err(ConvError::PosOverflow));
    }

    #[test]
    fn value_into_mirrors_value_from() {
        let widened: Result<i32, ConvError> = 10_u8.value_into();
        assert_eq!(widened, Ok(10));
        let narrowed: Result<u8, ConvError> = 1000_i32.value_into();
        assert_eq!(narrowed, Err(ConvError::PosOverflow));
    }

    #[test]
    fn exact_integer_to_float_conversions_never_fail() {
        assert_eq!(f32::value_from(10_u8), Ok(10.0_f32));
        assert_eq!(f32::value_from(-10_i16), Ok(-10.0_f32));
        assert_eq!(f64::value_from(-10_i32), Ok(-10.0_f64));
        assert_eq!(f64::value_from(u32::MAX), Ok(f64::from(u32::MAX)));
        assert_eq!(f64::value_from(i32::MIN), Ok(f64::from(i32::MIN)));
    }

    #[test]
    fn i8_round_trips_through_every_wider_signed_type() {
        for src in i8::MIN..=i8::MAX {
            assert_eq!(i16::value_from(src).and_then(i8::value_from), Ok(src));
            assert_eq!(i32::value_from(src).and_then(i8::value_from), Ok(src));
            assert_eq!(i64::value_from(src).and_then(i8::value_from), Ok(src));
            assert_eq!(i128::value_from(src).and_then(i8::value_from), Ok(src));
            assert_eq!(isize::value_from(src).and_then(i8::value_from), Ok(src));
        }
    }

    #[test]
    fn i8_to_u8_matches_its_sign_exactly() {
        for src in i8::MIN..=i8::MAX {
            let converted = u8::value_from(src);
            if src.is_negative() {
                assert_eq!(converted, Err(ConvError::NegOverflow), "src: {src}");
            } else {
                let expected = u8::try_from(src).expect("non-negative i8 fits u8");
                assert_eq!(converted, Ok(expected), "src: {src}");
            }
        }
    }

    #[test]
    fn u8_round_trips_through_every_wider_type() {
        for src in 0..=u8::MAX {
            assert_eq!(u16::value_from(src).and_then(u8::value_from), Ok(src));
            assert_eq!(u32::value_from(src).and_then(u8::value_from), Ok(src));
            assert_eq!(u64::value_from(src).and_then(u8::value_from), Ok(src));
            assert_eq!(u128::value_from(src).and_then(u8::value_from), Ok(src));
            assert_eq!(usize::value_from(src).and_then(u8::value_from), Ok(src));
            assert_eq!(i16::value_from(src).and_then(u8::value_from), Ok(src));
            assert_eq!(i32::value_from(src).and_then(u8::value_from), Ok(src));
            assert_eq!(i64::value_from(src).and_then(u8::value_from), Ok(src));
            assert_eq!(i128::value_from(src).and_then(u8::value_from), Ok(src));
            assert_eq!(isize::value_from(src).and_then(u8::value_from), Ok(src));
        }
    }

    #[test]
    fn u8_to_i8_matches_the_sign_bit_boundary() {
        let boundary = u8::try_from(i8::MAX).expect("i8::MAX fits in u8");
        for src in 0..=u8::MAX {
            let converted = i8::value_from(src);
            if src <= boundary {
                let expected = i8::try_from(src).expect("src <= i8::MAX");
                assert_eq!(converted, Ok(expected), "src: {src}");
            } else {
                assert_eq!(converted, Err(ConvError::PosOverflow), "src: {src}");
            }
        }
    }

    #[test]
    fn i16_round_trips_through_every_wider_signed_type() {
        for src in i16::MIN..=i16::MAX {
            assert_eq!(i32::value_from(src).and_then(i16::value_from), Ok(src));
            assert_eq!(i64::value_from(src).and_then(i16::value_from), Ok(src));
            assert_eq!(i128::value_from(src).and_then(i16::value_from), Ok(src));
            assert_eq!(isize::value_from(src).and_then(i16::value_from), Ok(src));
        }
    }

    #[test]
    fn i16_to_u16_matches_its_sign_exactly() {
        for src in i16::MIN..=i16::MAX {
            let converted = u16::value_from(src);
            if src.is_negative() {
                assert_eq!(converted, Err(ConvError::NegOverflow), "src: {src}");
            } else {
                let expected = u16::try_from(src).expect("non-negative i16 fits u16");
                assert_eq!(converted, Ok(expected), "src: {src}");
            }
        }
    }

    #[test]
    fn u16_round_trips_through_every_wider_type() {
        for src in 0..=u16::MAX {
            assert_eq!(u32::value_from(src).and_then(u16::value_from), Ok(src));
            assert_eq!(u64::value_from(src).and_then(u16::value_from), Ok(src));
            assert_eq!(u128::value_from(src).and_then(u16::value_from), Ok(src));
            assert_eq!(usize::value_from(src).and_then(u16::value_from), Ok(src));
            assert_eq!(i32::value_from(src).and_then(u16::value_from), Ok(src));
            assert_eq!(i64::value_from(src).and_then(u16::value_from), Ok(src));
            assert_eq!(i128::value_from(src).and_then(u16::value_from), Ok(src));
            assert_eq!(isize::value_from(src).and_then(u16::value_from), Ok(src));
        }
    }

    #[test]
    fn u16_to_i16_matches_the_sign_bit_boundary() {
        let boundary = u16::try_from(i16::MAX).expect("i16::MAX fits in u16");
        for src in 0..=u16::MAX {
            let converted = i16::value_from(src);
            if src <= boundary {
                let expected = i16::try_from(src).expect("src <= i16::MAX");
                assert_eq!(converted, Ok(expected), "src: {src}");
            } else {
                assert_eq!(converted, Err(ConvError::PosOverflow), "src: {src}");
            }
        }
    }
}
