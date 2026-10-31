// Copyright (C) 2026 Fred Clausen
// SPDX-License-Identifier: GPL-3.0-or-later

//! Zero-sized rounding-scheme markers used as the second type parameter of
//! [`crate::ApproxFrom`] / [`crate::ApproxInto`].
//!
//! Each marker names one rounding behaviour precisely, so a lossy
//! conversion's rounding is visible at the call site instead of being
//! implied by whichever `as`-cast or library function happened to be
//! used.

/// Round to the nearest integer, ties away from zero -- matches C
/// `round()`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct RoundToNearest;

/// Round to the nearest integer, ties to even.
///
/// Matches C `nearbyint()` / `rint()` in the default (round-to-nearest)
/// rounding mode, and is the rounding IEEE 754 arithmetic itself uses for
/// inexact float-to-float and integer-to-float conversions.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct RoundToNearestEven;

/// Truncate toward zero -- matches a C numeric cast (`(int)x`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct RoundToZero;

/// Round toward negative infinity -- matches C `floor()`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct RoundDown;

/// Round toward positive infinity -- matches C `ceil()`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct RoundUp;

#[cfg(test)]
mod tests {
    use super::{RoundDown, RoundToNearest, RoundToNearestEven, RoundToZero, RoundUp};

    /// Every scheme marker is zero-sized and derives `Default`; asserting
    /// through a generic helper (rather than `Type::default()` at each
    /// call site) keeps this a genuine `Default` exercise instead of a
    /// `Type::default()` unit-struct literal clippy would rather see
    /// written as just `Type`.
    fn assert_zero_sized_default<T: Default + PartialEq + std::fmt::Debug>(expected: &T) {
        assert_eq!(size_of::<T>(), 0);
        assert_eq!(&T::default(), expected);
    }

    #[test]
    fn schemes_are_zero_sized_default_constructible_markers() {
        assert_zero_sized_default(&RoundToNearest);
        assert_zero_sized_default(&RoundToNearestEven);
        assert_zero_sized_default(&RoundToZero);
        assert_zero_sized_default(&RoundDown);
        assert_zero_sized_default(&RoundUp);
    }
}
