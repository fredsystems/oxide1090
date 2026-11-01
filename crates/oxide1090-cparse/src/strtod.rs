// Copyright (C) 2026 Fred Clausen
// SPDX-License-Identifier: GPL-3.0-or-later

//! `strtod` and `atof` as glibc implements them in the C locale.

use crate::cursor::Cursor;
use crate::decimal::Decimal;
use crate::hexfloat;
use crate::parsed::{Parsed, Range};

/// The sign bit of an `f64`.
const SIGN_BIT: u64 = 1 << 63;

/// glibc's default quiet NaN, positive sign: what `nan` and `nan(...)`
/// produce. `f64::NAN` has the same bits, but is not documented to.
const QUIET_NAN_BITS: u64 = 0x7ff8_0000_0000_0000;

const fn with_sign(magnitude: f64, negative: bool) -> f64 {
    if negative {
        f64::from_bits(magnitude.to_bits() | SIGN_BIT)
    } else {
        magnitude
    }
}

/// Consumes `inf`, `infinity`, `nan`, or `nan(n-char-sequence)` (any case)
/// and returns the value it denotes.
///
/// The payload glibc stores for `nan(...)` is not reproduced; the result is
/// the default quiet NaN, carrying the sign.
fn scan_special(cursor: &mut Cursor<'_>, negative: bool) -> Option<f64> {
    if cursor.take_literal(b"inf") {
        cursor.take_literal(b"inity");
        return Some(with_sign(f64::INFINITY, negative));
    }
    if cursor.take_literal(b"nan") {
        if cursor.peek() == Some(b'(') {
            let mut length = 0;
            while cursor
                .peek_at(1 + length)
                .is_some_and(|b| b.is_ascii_alphanumeric() || b == b'_')
            {
                length += 1;
            }
            if cursor.peek_at(1 + length) == Some(b')') {
                cursor.advance(length + 2);
            }
        }
        return Some(with_sign(f64::from_bits(QUIET_NAN_BITS), negative));
    }
    None
}

/// C `strtod`: parses a `double` from the start of `input`.
///
/// `input` is read as a C string, so it ends at its first NUL byte. Leading
/// `isspace` bytes and one `+` or `-` are skipped. Then one of these is read,
/// the longest prefix that forms one, with every letter in either case:
///
/// - decimal: digits with an optional point and an optional exponent
///   `e[+-]digits`. An exponent with no digit is not consumed, so `1e+`
///   consumes only the `1`;
/// - hexadecimal: `0x` then hex digits with an optional point and an
///   optional binary exponent `p[+-]digits`, likewise unconsumed when
///   incomplete. `0x` with no hex digit after it converts as the lone `0`;
/// - `inf` or `infinity`;
/// - `nan`, or `nan(` alphanumerics and `_` `)`. A malformed parenthesised
///   part is not consumed. The NaN payload glibc derives from it is not
///   reproduced.
///
/// When nothing matches the result is `0.0` with `consumed == 0`.
///
/// Decimal results are correctly rounded (nearest, ties to even), and so are
/// hex results. [`Range::Overflow`] marks a result that became an infinity
/// (the sign is kept). [`Range::Underflow`] marks a tiny inexact result, zero
/// or subnormal, judged exactly as glibc does on `x86_64` and `aarch64`
/// (tininess after rounding to 53 bits). Both are `ERANGE` in glibc.
/// `-0` and an underflow of a negative value give `-0.0`; `-nan` has its sign
/// bit set.
///
/// # Examples
///
/// ```
/// use oxide1090_cparse::{Range, strtod};
///
/// let parsed = strtod(b" -0x1.8p1xyz");
/// assert_eq!((parsed.value, parsed.consumed, parsed.range), (-3.0, 9, Range::InRange));
///
/// assert_eq!(strtod(b"1e400").range, Range::Overflow);
/// assert_eq!(strtod(b"1e+").consumed, 1);
/// ```
#[must_use]
pub fn strtod(input: &[u8]) -> Parsed<f64> {
    let mut cursor = Cursor::new(input);
    cursor.skip_space();
    let negative = cursor.take_sign();

    if let Some(value) = scan_special(&mut cursor, negative) {
        return Parsed::new(value, cursor.pos(), Range::InRange);
    }

    let is_hex = cursor.peek() == Some(b'0') && matches!(cursor.peek_at(1), Some(b'x' | b'X'));
    let (magnitude, range) = if is_hex {
        let after_zero = cursor.pos() + 1;
        cursor.advance(2);
        if hexfloat::has_digits(&cursor) {
            hexfloat::scan(&mut cursor)
        } else {
            // "0x" without a hex digit converts as the "0" before the x.
            cursor.set_pos(after_zero);
            (0.0, Range::InRange)
        }
    } else {
        match Decimal::scan(&mut cursor) {
            Some(decimal) => decimal.convert(),
            None => return Parsed::new(0.0, 0, Range::InRange),
        }
    };
    Parsed::new(with_sign(magnitude, negative), cursor.pos(), range)
}

/// C `atof`: the value of [`strtod`].
///
/// # Examples
///
/// ```
/// use oxide1090_cparse::atof;
///
/// assert!((atof(b"2.5kg") - 2.5).abs() < f64::EPSILON);
/// ```
#[must_use]
pub fn atof(input: &[u8]) -> f64 {
    strtod(input).value
}

#[cfg(test)]
mod tests {
    use super::{atof, strtod};
    use crate::parsed::Range;

    /// (bit pattern, consumed, range), so signed zeros and NaNs compare exactly.
    fn parse(input: &str) -> (u64, usize, Range) {
        let parsed = strtod(input.as_bytes());
        (parsed.value.to_bits(), parsed.consumed, parsed.range)
    }

    fn bits(value: f64) -> u64 {
        value.to_bits()
    }

    const NAN: u64 = 0x7ff8_0000_0000_0000;
    const NEG_NAN: u64 = 0xfff8_0000_0000_0000;

    #[test]
    fn decimal_forms() {
        assert_eq!(parse("1"), (bits(1.0), 1, Range::InRange));
        assert_eq!(parse("  +.5e"), (bits(0.5), 5, Range::InRange));
        assert_eq!(parse("-12.5e1x"), (bits(-125.0), 7, Range::InRange));
        assert_eq!(parse("1.e1"), (bits(10.0), 4, Range::InRange));
        assert_eq!(parse("1_0"), (bits(1.0), 1, Range::InRange));
        assert_eq!(parse("00x1"), (bits(0.0), 2, Range::InRange));
    }

    #[test]
    fn nothing_to_convert() {
        for text in ["", ".", "-.", ".e1", "- 1", "+-1", "x", "e5", "   ", "0b1"] {
            let (value, consumed, range) = parse(text);
            let expected_consumed = usize::from(text == "0b1");
            assert_eq!(
                (value, consumed, range),
                (bits(0.0), expected_consumed, Range::InRange),
                "{text:?}"
            );
        }
    }

    #[test]
    fn signed_zero() {
        assert_eq!(parse("-0"), (bits(-0.0), 2, Range::InRange));
        assert_eq!(parse("+0"), (bits(0.0), 2, Range::InRange));
        assert_eq!(parse("-0x"), (bits(-0.0), 2, Range::InRange));
        assert_eq!(parse("-0x0"), (bits(-0.0), 4, Range::InRange));
        assert_eq!(parse("-1e-400"), (bits(-0.0), 7, Range::Underflow));
        assert_eq!(parse("-0x1p-1100"), (bits(-0.0), 10, Range::Underflow));
    }

    #[test]
    fn hex_forms() {
        assert_eq!(parse("0x1p3"), (bits(8.0), 5, Range::InRange));
        assert_eq!(parse("0X1P+3z"), (bits(8.0), 6, Range::InRange));
        assert_eq!(parse("0x.8"), (bits(0.5), 4, Range::InRange));
        assert_eq!(parse("0x1.p1"), (bits(2.0), 6, Range::InRange));
        assert_eq!(parse("-0x1.8p1"), (bits(-3.0), 8, Range::InRange));
        assert_eq!(parse("0x1p"), (bits(1.0), 3, Range::InRange));
        assert_eq!(parse("0x1p+"), (bits(1.0), 3, Range::InRange));
    }

    #[test]
    fn hex_prefix_without_digits_converts_as_zero() {
        for text in ["0x", "0xg", "0x.p1", "0xp1", "0x-1", "0x 1", "0x."] {
            assert_eq!(parse(text), (bits(0.0), 1, Range::InRange), "{text:?}");
        }
    }

    #[test]
    fn infinities() {
        assert_eq!(parse("inf"), (bits(f64::INFINITY), 3, Range::InRange));
        assert_eq!(parse("-INF"), (bits(f64::NEG_INFINITY), 4, Range::InRange));
        assert_eq!(
            parse("  iNfInItY!"),
            (bits(f64::INFINITY), 10, Range::InRange)
        );
        assert_eq!(parse("infin"), (bits(f64::INFINITY), 3, Range::InRange));
        assert_eq!(parse("infinityx"), (bits(f64::INFINITY), 8, Range::InRange));
    }

    #[test]
    fn nans() {
        assert_eq!(parse("nan"), (NAN, 3, Range::InRange));
        assert_eq!(parse("NaN()"), (NAN, 5, Range::InRange));
        assert_eq!(parse("-nan"), (NEG_NAN, 4, Range::InRange));
        assert_eq!(parse("  -nan(0x12)"), (NEG_NAN, 12, Range::InRange));
        assert_eq!(parse("nan(_a1)x"), (NAN, 8, Range::InRange));
    }

    #[test]
    fn malformed_nan_payload_is_left_unconsumed() {
        for text in ["nan(", "nan(a b)", "nan(a-)", "nan(abc", "nan(#)"] {
            assert_eq!(parse(text), (NAN, 3, Range::InRange), "{text:?}");
        }
    }

    #[test]
    fn range_outcomes() {
        assert_eq!(parse("1e400"), (bits(f64::INFINITY), 5, Range::Overflow));
        assert_eq!(
            parse("-1e400"),
            (bits(f64::NEG_INFINITY), 6, Range::Overflow)
        );
        assert_eq!(parse("0x1p1024"), (bits(f64::INFINITY), 8, Range::Overflow));
        assert_eq!(parse("1e-330"), (bits(0.0), 6, Range::Underflow));
        assert_eq!(parse("0x1p-1074"), (1, 9, Range::InRange));
        assert_eq!(parse("0x1p-1075"), (0, 9, Range::Underflow));
    }

    #[test]
    fn nul_ends_the_input() {
        let parsed = strtod(b"1.5\x00e3");
        assert_eq!((parsed.value.to_bits(), parsed.consumed), (bits(1.5), 3));
        assert_eq!(strtod(b"\x001").consumed, 0);
    }

    #[test]
    fn atof_is_the_strtod_value() {
        assert_eq!(bits(atof(b"-2.5abc")), bits(-2.5));
        assert_eq!(bits(atof(b"abc")), bits(0.0));
        assert_eq!(bits(atof(b"0x10")), bits(16.0));
    }
}
