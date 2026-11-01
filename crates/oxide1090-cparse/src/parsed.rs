// Copyright (C) 2026 Fred Clausen
// SPDX-License-Identifier: GPL-3.0-or-later

//! The result type every prefix-parsing function returns.

/// Whether a conversion stayed inside its result type, mirroring the
/// `errno` glibc leaves behind.
///
/// The C library reports `ERANGE` for both an overflow and an underflow,
/// and `EINVAL` for an unusable base; `errno` stays untouched otherwise.
/// This enum keeps the two `ERANGE` directions apart, since the information
/// is free, but a caller reproducing C behaviour should treat
/// [`Range::Overflow`] and [`Range::Underflow`] alike.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Range {
    /// The value was converted without leaving the result type's range
    /// (glibc leaves `errno` untouched).
    InRange,
    /// The magnitude was too large: the value saturated (integers) or
    /// became an infinity (`strtod`). glibc sets `errno` to `ERANGE`.
    Overflow,
    /// The value was too negative for a signed integer (saturated to
    /// `MIN`), or a `strtod` result was tiny and inexact (zero or
    /// subnormal). glibc sets `errno` to `ERANGE`.
    Underflow,
    /// The base passed to `strtol`, `strtoll`, or `strtoul` was neither 0
    /// nor in `2..=36`. Nothing was parsed. glibc sets `errno` to `EINVAL`.
    InvalidBase,
}

/// A parsed value, the number of bytes consumed, and the [`Range`] outcome.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Parsed<T> {
    /// The converted value. `0` (or `0.0`) when nothing could be converted.
    pub value: T,
    /// The offset of the first byte not consumed, counted from the start
    /// of the input: glibc's `endptr - nptr`. `0` when nothing could be
    /// converted.
    pub consumed: usize,
    /// How the conversion relates to the result type's range.
    pub range: Range,
}

impl<T> Parsed<T> {
    /// A successful conversion.
    pub(crate) const fn new(value: T, consumed: usize, range: Range) -> Self {
        Self {
            value,
            consumed,
            range,
        }
    }
}
