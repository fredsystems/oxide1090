// Copyright (C) 2026 Fred Clausen
// SPDX-License-Identifier: GPL-3.0-or-later

//! `strtol`, `strtoll`, `strtoul`, `atoi`, and `atol` as glibc implements
//! them in the C locale.

use crate::cursor::{Cursor, digit_value};
use crate::parsed::{Parsed, Range};

/// The sign-less result of scanning an integer prefix.
struct Scanned {
    negative: bool,
    magnitude: u64,
    /// The digits did not fit in a `u64`.
    overflow: bool,
    consumed: usize,
}

/// Scans the prefix glibc's `strtol` family accepts: leading space, a sign,
/// an optional `0x` / `0b` prefix, then digits. `None` for an unusable base.
///
/// glibc 2.38 and later also accept a `0b` / `0B` prefix for base 0 and 2
/// when built for C23 or `_GNU_SOURCE`, which is how the reference is built.
fn scan(input: &[u8], base: u32) -> Option<Scanned> {
    if base == 1 || base > 36 {
        return None;
    }
    let mut cursor = Cursor::new(input);
    cursor.skip_space();
    let negative = cursor.take_sign();

    let mut radix = base;
    let mut after_prefix_zero = None;
    if cursor.peek() == Some(b'0') {
        let marker = cursor.peek_at(1).map(|byte| byte.to_ascii_lowercase());
        if matches!(marker, Some(b'x')) && matches!(base, 0 | 16) {
            after_prefix_zero = Some(cursor.pos() + 1);
            cursor.advance(2);
            radix = 16;
        } else if matches!(marker, Some(b'b')) && matches!(base, 0 | 2) {
            after_prefix_zero = Some(cursor.pos() + 1);
            cursor.advance(2);
            radix = 2;
        } else if base == 0 {
            radix = 8;
        }
    } else if base == 0 {
        radix = 10;
    }

    let mut magnitude: u64 = 0;
    let mut overflow = false;
    let mut digits = 0_usize;
    while let Some(digit) = cursor.peek().and_then(digit_value).filter(|&d| d < radix) {
        digits += 1;
        match magnitude
            .checked_mul(u64::from(radix))
            .and_then(|scaled| scaled.checked_add(u64::from(digit)))
        {
            Some(next) => magnitude = next,
            None => overflow = true,
        }
        cursor.advance(1);
    }

    let consumed = if digits == 0 {
        // A prefix with no digit after it converts as the "0" before it.
        after_prefix_zero.unwrap_or(0)
    } else {
        cursor.pos()
    };
    Some(Scanned {
        negative,
        magnitude,
        overflow,
        consumed,
    })
}

const fn invalid_base<T>(value: T) -> Parsed<T> {
    Parsed::new(value, 0, Range::InvalidBase)
}

/// C `strtol` on an LP64 target: parses a `long` from the start of `input`.
///
/// `input` is read as a C string, so it ends at its first NUL byte. Leading
/// `isspace` bytes and one `+` or `-` are skipped, then digits in `base`
/// (0, or `2..=36`) are read. Base 0 picks the base from a `0x` / `0X`
/// (hex), `0b` / `0B` (binary), or leading `0` (octal) prefix, and bases 16
/// and 2 accept their own prefix. A prefix with no digit after it converts
/// as the lone `0` before it. When no digits are found the result is
/// `0` with `consumed == 0`.
///
/// A value outside `i64` saturates to `i64::MAX` ([`Range::Overflow`]) or
/// `i64::MIN` ([`Range::Underflow`]); both are `ERANGE` in glibc, and all the
/// digits are still consumed. An invalid `base` returns `0` with
/// [`Range::InvalidBase`] (`EINVAL`) and `consumed == 0`.
///
/// # Examples
///
/// ```
/// use oxide1090_cparse::{Range, strtol};
///
/// let parsed = strtol(b"  -0x1fz", 0);
/// assert_eq!((parsed.value, parsed.consumed, parsed.range), (-31, 7, Range::InRange));
/// ```
#[must_use]
pub fn strtol(input: &[u8], base: u32) -> Parsed<i64> {
    let Some(scanned) = scan(input, base) else {
        return invalid_base(0);
    };
    let (value, range) = if scanned.overflow {
        saturate(scanned.negative)
    } else if scanned.negative {
        match i64::try_from(scanned.magnitude) {
            Ok(magnitude) => (-magnitude, Range::InRange),
            Err(_) if scanned.magnitude == i64::MIN.unsigned_abs() => (i64::MIN, Range::InRange),
            Err(_) => saturate(true),
        }
    } else {
        i64::try_from(scanned.magnitude).map_or_else(|_| saturate(false), |v| (v, Range::InRange))
    };
    Parsed::new(value, scanned.consumed, range)
}

const fn saturate(negative: bool) -> (i64, Range) {
    if negative {
        (i64::MIN, Range::Underflow)
    } else {
        (i64::MAX, Range::Overflow)
    }
}

/// C `strtoll`; identical to [`strtol`] on the LP64 targets this workspace
/// supports, where `long` and `long long` are both 64 bits.
#[must_use]
pub fn strtoll(input: &[u8], base: u32) -> Parsed<i64> {
    strtol(input, base)
}

/// C `strtoul` on an LP64 target: parses an `unsigned long`.
///
/// Parsing follows [`strtol`]. A leading `-` negates the value modulo 2^64
/// (`"-1"` gives `u64::MAX` with [`Range::InRange`]), as C specifies. A
/// magnitude that does not fit in a `u64` gives `u64::MAX` with
/// [`Range::Overflow`], whatever the sign.
///
/// # Examples
///
/// ```
/// use oxide1090_cparse::{Range, strtoul};
///
/// assert_eq!(strtoul(b"-1", 10).value, u64::MAX);
/// assert_eq!(strtoul(b"18446744073709551616", 10).range, Range::Overflow);
/// ```
#[must_use]
pub fn strtoul(input: &[u8], base: u32) -> Parsed<u64> {
    let Some(scanned) = scan(input, base) else {
        return invalid_base(0);
    };
    if scanned.overflow {
        return Parsed::new(u64::MAX, scanned.consumed, Range::Overflow);
    }
    let value = if scanned.negative {
        scanned.magnitude.wrapping_neg()
    } else {
        scanned.magnitude
    };
    Parsed::new(value, scanned.consumed, Range::InRange)
}

/// C `atol`: the value of [`strtol`] in base 10.
#[must_use]
pub fn atol(input: &[u8]) -> i64 {
    strtol(input, 10).value
}

/// C `atoi` as glibc builds it: `(int) strtol(input, NULL, 10)`, which keeps
/// the low 32 bits of the saturated 64-bit result.
///
/// # Examples
///
/// ```
/// use oxide1090_cparse::atoi;
///
/// assert_eq!(atoi(b"42abc"), 42);
/// assert_eq!(atoi(b"4294967297"), 1);
/// ```
#[must_use]
pub fn atoi(input: &[u8]) -> i32 {
    let [a, b, c, d, ..] = atol(input).to_le_bytes();
    i32::from_le_bytes([a, b, c, d])
}

#[cfg(test)]
mod tests {
    use super::{atoi, atol, strtol, strtoll, strtoul};
    use crate::parsed::{Parsed, Range};

    fn long(input: &str, base: u32) -> (i64, usize, Range) {
        let parsed = strtol(input.as_bytes(), base);
        (parsed.value, parsed.consumed, parsed.range)
    }

    fn ulong(input: &str, base: u32) -> (u64, usize, Range) {
        let parsed = strtoul(input.as_bytes(), base);
        (parsed.value, parsed.consumed, parsed.range)
    }

    #[test]
    fn plain_decimal() {
        assert_eq!(long("123", 10), (123, 3, Range::InRange));
        assert_eq!(long("-123", 10), (-123, 4, Range::InRange));
        assert_eq!(long("+7x", 10), (7, 2, Range::InRange));
    }

    #[test]
    fn leading_space_is_skipped_and_counted() {
        assert_eq!(long(" \t\n\x0b\x0c\r5", 10), (5, 7, Range::InRange));
        assert_eq!(long("  - 5", 10), (0, 0, Range::InRange));
    }

    #[test]
    fn no_digits_consumes_nothing() {
        assert_eq!(long("", 10), (0, 0, Range::InRange));
        assert_eq!(long("+", 10), (0, 0, Range::InRange));
        assert_eq!(long("x", 16), (0, 0, Range::InRange));
        assert_eq!(long("  -z", 10), (0, 0, Range::InRange));
    }

    #[test]
    fn base_zero_detects_hex_octal_binary_and_decimal() {
        assert_eq!(long("0x1F", 0), (31, 4, Range::InRange));
        assert_eq!(long("0X1f", 0), (31, 4, Range::InRange));
        assert_eq!(long("017", 0), (15, 3, Range::InRange));
        assert_eq!(long("0b101", 0), (5, 5, Range::InRange));
        assert_eq!(long("0B11", 0), (3, 4, Range::InRange));
        assert_eq!(long("19", 0), (19, 2, Range::InRange));
        assert_eq!(long("08", 0), (0, 1, Range::InRange));
        assert_eq!(long("0", 0), (0, 1, Range::InRange));
    }

    #[test]
    fn explicit_bases_accept_only_their_own_prefix() {
        assert_eq!(long("0x1f", 16), (31, 4, Range::InRange));
        assert_eq!(long("0b11", 2), (3, 4, Range::InRange));
        assert_eq!(long("0x1", 10), (0, 1, Range::InRange));
        assert_eq!(long("0x1", 8), (0, 1, Range::InRange));
        assert_eq!(long("0b1", 16), (0xb1, 3, Range::InRange));
        assert_eq!(long("zZ", 36), (1295, 2, Range::InRange));
    }

    #[test]
    fn prefix_without_digits_converts_as_the_zero() {
        assert_eq!(long("0x", 0), (0, 1, Range::InRange));
        assert_eq!(long("0xg", 16), (0, 1, Range::InRange));
        assert_eq!(long("0b", 2), (0, 1, Range::InRange));
        assert_eq!(long("0b2", 0), (0, 1, Range::InRange));
        assert_eq!(long("  -0x", 0), (0, 4, Range::InRange));
    }

    #[test]
    fn invalid_base_reports_einval_equivalent() {
        for base in [1, 37, 100, u32::MAX] {
            assert_eq!(long("5", base), (0, 0, Range::InvalidBase), "{base}");
            assert_eq!(ulong("5", base), (0, 0, Range::InvalidBase), "{base}");
        }
    }

    #[test]
    fn signed_limits_and_saturation() {
        assert_eq!(
            long("9223372036854775807", 10),
            (i64::MAX, 19, Range::InRange)
        );
        assert_eq!(
            long("9223372036854775808", 10),
            (i64::MAX, 19, Range::Overflow)
        );
        assert_eq!(
            long("-9223372036854775808", 10),
            (i64::MIN, 20, Range::InRange)
        );
        assert_eq!(
            long("-9223372036854775809", 10),
            (i64::MIN, 20, Range::Underflow)
        );
        assert_eq!(
            long("-0x8000000000000000", 0),
            (i64::MIN, 19, Range::InRange)
        );
        assert_eq!(
            long("-zzzzzzzzzzzzzzz", 36),
            (i64::MIN, 16, Range::Underflow)
        );
        assert_eq!(
            long("99999999999999999999999x", 10),
            (i64::MAX, 23, Range::Overflow)
        );
    }

    #[test]
    fn strtoll_matches_strtol() {
        assert_eq!(strtoll(b"-77", 10), strtol(b"-77", 10));
        assert_eq!(strtoll(b"1", 1), strtol(b"1", 1));
    }

    #[test]
    fn unsigned_negation_wraps() {
        assert_eq!(ulong("-1", 10), (u64::MAX, 2, Range::InRange));
        assert_eq!(ulong("-18446744073709551615", 10), (1, 21, Range::InRange));
        assert_eq!(ulong("-0", 10), (0, 2, Range::InRange));
    }

    #[test]
    fn unsigned_overflow_saturates_whatever_the_sign() {
        assert_eq!(
            ulong("18446744073709551615", 10),
            (u64::MAX, 20, Range::InRange)
        );
        assert_eq!(
            ulong("18446744073709551616", 10),
            (u64::MAX, 20, Range::Overflow)
        );
        assert_eq!(
            ulong("-18446744073709551616", 10),
            (u64::MAX, 21, Range::Overflow)
        );
        assert_eq!(
            ulong("0xffffffffffffffff", 16),
            (u64::MAX, 18, Range::InRange)
        );
    }

    #[test]
    fn nul_ends_the_input() {
        assert_eq!(strtol(b"12\x0034", 10), Parsed::new(12, 2, Range::InRange));
        assert_eq!(strtol(b"\x0012", 10), Parsed::new(0, 0, Range::InRange));
    }

    #[test]
    fn atol_and_atoi_use_base_ten() {
        assert_eq!(atol(b" 0x10"), 0);
        assert_eq!(atol(b"-12345678901"), -12_345_678_901);
        assert_eq!(atoi(b"123abc"), 123);
        assert_eq!(atoi(b"junk"), 0);
    }

    #[test]
    fn atoi_keeps_the_low_32_bits_of_the_saturated_value() {
        assert_eq!(atoi(b"2147483648"), i32::MIN);
        assert_eq!(atoi(b"4294967297"), 1);
        assert_eq!(atoi(b"-2147483649"), i32::MAX);
        assert_eq!(atoi(b"99999999999999999999"), -1);
        assert_eq!(atoi(b"-99999999999999999999"), 0);
    }
}
