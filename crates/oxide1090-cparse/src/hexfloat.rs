// Copyright (C) 2026 Fred Clausen
// SPDX-License-Identifier: GPL-3.0-or-later

//! The hexadecimal-float form of `strtod`: `0x` hex digits, an optional
//! point and fraction, and an optional binary exponent, rounded to an `f64`
//! half-to-even.

use crate::cursor::{Cursor, digit_value};
use crate::parsed::Range;

/// Mantissa bits of a normal `f64`, counting the implicit leading one.
const PRECISION: i64 = 53;

/// The exponent of the leading bit of the smallest normal number.
const MIN_NORMAL_EXPONENT: i64 = -1022;

/// The exponent of the leading bit of the largest finite number.
const MAX_EXPONENT: i64 = 1023;

/// The weight of the least significant bit of the smallest subnormal
/// (`2^-1074`), as an offset from the exponent of a leading bit: a number
/// whose leading bit has exponent `E` keeps `E + 1075` bits at most.
const SUBNORMAL_BIAS: i64 = 1075;

/// The scanned mantissa and exponent of a hex float, as
/// `bits * 2^exp2` plus a nonzero tail below `bits` when `sticky` is set.
#[derive(Debug, PartialEq, Eq)]
struct HexValue {
    bits: u64,
    sticky: bool,
    exp2: i64,
}

fn hex_digit(byte: u8) -> Option<u32> {
    digit_value(byte).filter(|&digit| digit < 16)
}

/// True when the cursor, positioned just after `0x`, is at a hex digit or at
/// a point followed by one: the condition glibc needs to read a hex float
/// rather than the lone `0` before the `x`.
pub(crate) fn has_digits(cursor: &Cursor<'_>) -> bool {
    match cursor.peek() {
        Some(b'.') => cursor.peek_at(1).and_then(hex_digit).is_some(),
        Some(byte) => hex_digit(byte).is_some(),
        None => false,
    }
}

/// Scans the hex digits, point, and exponent after `0x` (which must satisfy
/// [`has_digits`]) and converts them. An incomplete `p` exponent is left
/// unconsumed.
pub(crate) fn scan(cursor: &mut Cursor<'_>) -> (f64, Range) {
    let mut bits: u64 = 0;
    let mut sticky = false;
    let mut exp2: i64 = 0;
    let mut in_fraction = false;
    loop {
        match cursor.peek() {
            Some(b'.') if !in_fraction => in_fraction = true,
            Some(byte) => {
                let Some(digit) = hex_digit(byte) else { break };
                if bits >> 60 == 0 {
                    bits = (bits << 4) | u64::from(digit);
                    if in_fraction {
                        exp2 -= 4;
                    }
                } else {
                    sticky |= digit != 0;
                    if !in_fraction {
                        exp2 += 4;
                    }
                }
            }
            None => break,
        }
        cursor.advance(1);
    }
    let exponent = cursor.take_exponent(b'p').unwrap_or(0);
    convert(&HexValue {
        bits,
        sticky,
        exp2: exp2.saturating_add(exponent),
    })
}

/// Rounds `value` to an `f64` magnitude, returning glibc's range outcome.
fn convert(value: &HexValue) -> (f64, Range) {
    if value.bits == 0 {
        return (0.0, Range::InRange);
    }
    let leading_zeros = value.bits.leading_zeros();
    let normalised = value.bits << leading_zeros;
    // Exponent of the leading bit.
    let exponent = value
        .exp2
        .saturating_add(63)
        .saturating_sub(i64::from(leading_zeros));
    if exponent > MAX_EXPONENT {
        return (f64::INFINITY, Range::Overflow);
    }
    let kept = exponent.saturating_add(SUBNORMAL_BIAS).min(PRECISION);
    let Ok(kept_bits) = u32::try_from(kept) else {
        // Below half the smallest subnormal: rounds to zero.
        return (0.0, Range::Underflow);
    };

    let drop = 64 - kept_bits;
    let wide = u128::from(normalised);
    let mut kept_part = wide >> drop;
    let remainder = wide & ((1_u128 << drop) - 1);
    let half = 1_u128 << (drop - 1);
    let round_up = remainder > half || (remainder == half && (value.sticky || kept_part & 1 == 1));
    let inexact = remainder != 0 || value.sticky;
    kept_part += u128::from(round_up);
    let rounded = u64::try_from(kept_part).unwrap_or_default();

    let magnitude_bits = if kept == PRECISION {
        let biased = u64::try_from(exponent + 1023).unwrap_or_default();
        (biased << 52) + (rounded - (1 << 52))
    } else {
        rounded
    };
    let magnitude = f64::from_bits(magnitude_bits);
    if magnitude.is_infinite() {
        return (magnitude, Range::Overflow);
    }
    if exponent < MIN_NORMAL_EXPONENT && inexact && is_tiny_after_rounding(exponent, normalised) {
        return (magnitude, Range::Underflow);
    }
    (magnitude, Range::InRange)
}

/// glibc detects underflow after rounding to 53 bits with an unbounded
/// exponent: a value just under 2^-1022 whose 53-bit rounding reaches
/// 2^-1022 is not tiny. `exponent` is below -1022.
const fn is_tiny_after_rounding(exponent: i64, normalised: u64) -> bool {
    let all_ones = normalised >> 11 == (1 << 53) - 1;
    let rounds_up = normalised & 0x7ff >= 0x400;
    !(exponent == MIN_NORMAL_EXPONENT - 1 && all_ones && rounds_up)
}

#[cfg(test)]
mod tests {
    use super::{has_digits, scan};
    use crate::cursor::Cursor;
    use crate::parsed::Range;

    /// Scans the text after a `0x` prefix: (bits of the magnitude, consumed, range).
    fn hex(text: &str) -> (u64, usize, Range) {
        let mut cursor = Cursor::new(text.as_bytes());
        assert!(has_digits(&cursor), "{text:?}");
        let (value, range) = scan(&mut cursor);
        (value.to_bits(), cursor.pos(), range)
    }

    fn value(text: &str) -> (f64, usize, Range) {
        let (bits, consumed, range) = hex(text);
        (f64::from_bits(bits), consumed, range)
    }

    #[test]
    fn digits_must_follow_the_prefix() {
        for (text, expected) in [
            ("1", true),
            ("f", true),
            ("F", true),
            (".8", true),
            (".", false),
            (".p1", false),
            ("g", false),
            ("", false),
            ("-1", false),
            (" 1", false),
        ] {
            assert_eq!(
                has_digits(&Cursor::new(text.as_bytes())),
                expected,
                "{text:?}"
            );
        }
    }

    #[test]
    fn simple_values() {
        assert_eq!(value("1"), (1.0, 1, Range::InRange));
        assert_eq!(value("1.8p1"), (3.0, 5, Range::InRange));
        assert_eq!(value(".8"), (0.5, 2, Range::InRange));
        assert_eq!(value("1.p1"), (2.0, 4, Range::InRange));
        assert_eq!(value("A.8P+2"), (42.0, 6, Range::InRange));
        assert_eq!(value("ff"), (255.0, 2, Range::InRange));
        assert_eq!(value("0.1"), (0.0625, 3, Range::InRange));
    }

    #[test]
    fn incomplete_exponent_is_left_unconsumed() {
        assert_eq!(value("1p"), (1.0, 1, Range::InRange));
        assert_eq!(value("1p+"), (1.0, 1, Range::InRange));
        assert_eq!(value("1p+-3"), (1.0, 1, Range::InRange));
        assert_eq!(value("1p-1074.5"), (f64::from_bits(1), 7, Range::InRange));
    }

    #[test]
    fn zero_has_no_range_error_whatever_the_exponent() {
        assert_eq!(hex("0p99999"), (0, 7, Range::InRange));
        assert_eq!(hex("0.0p-99999999999999999999"), (0, 25, Range::InRange));
    }

    #[test]
    fn overflow_goes_to_infinity() {
        assert_eq!(value("1p1024"), (f64::INFINITY, 6, Range::Overflow));
        assert_eq!(
            value("1p99999999999999999999"),
            (f64::INFINITY, 22, Range::Overflow)
        );
        assert_eq!(
            value("1.fffffffffffff8p1023"),
            (f64::INFINITY, 21, Range::Overflow)
        );
        assert_eq!(
            value("1.fffffffffffffp1023"),
            (f64::MAX, 20, Range::InRange)
        );
        assert_eq!(
            value("1.fffffffffffff7p1023"),
            (f64::MAX, 21, Range::InRange)
        );
    }

    #[test]
    fn subnormals_round_half_to_even() {
        assert_eq!(hex("1p-1074"), (1, 7, Range::InRange));
        assert_eq!(hex("1p-1075"), (0, 7, Range::Underflow));
        assert_eq!(hex("1.000001p-1075"), (1, 14, Range::Underflow));
        assert_eq!(hex("1.8p-1074"), (2, 9, Range::Underflow));
        assert_eq!(hex("3p-1075"), (2, 7, Range::Underflow));
        assert_eq!(hex("1p-1076"), (0, 7, Range::Underflow));
        assert_eq!(hex("1p-9999999999"), (0, 13, Range::Underflow));
        assert_eq!(
            hex("0.fffffffffffffp-1022"),
            ((1 << 52) - 1, 21, Range::InRange)
        );
    }

    #[test]
    fn tininess_is_judged_after_53_bit_rounding() {
        let min_normal = 1_u64 << 52;
        assert_eq!(hex("1p-1022"), (min_normal, 7, Range::InRange));
        assert_eq!(
            hex("0.fffffffffffff8p-1022"),
            (min_normal, 22, Range::Underflow)
        );
        assert_eq!(
            hex("1.fffffffffffff7p-1023"),
            (min_normal, 22, Range::Underflow)
        );
        // Ties and everything above them round up to 2^-1022 at 53 bits.
        assert_eq!(
            hex("1.fffffffffffff8p-1023"),
            (min_normal, 22, Range::InRange)
        );
        assert_eq!(
            hex("1.ffffffffffffffp-1023"),
            (min_normal, 22, Range::InRange)
        );
        assert_eq!(
            hex("1.fffffffffffff8000001p-1023"),
            (min_normal, 28, Range::InRange)
        );
        assert_eq!(
            hex("1.00000000000008p-1022"),
            (min_normal, 22, Range::InRange)
        );
    }

    #[test]
    fn long_mantissas_use_every_digit() {
        // 20 digits: the dropped integer digits scale the value; the tail breaks ties.
        assert_eq!(
            value("10000000000000000000"),
            (2.0_f64.powi(76), 20, Range::InRange)
        );
        assert_eq!(value("1.00000000000008"), (1.0, 16, Range::InRange));
        assert_eq!(
            value("1.00000000000008000000000000000001"),
            (1.0 + f64::EPSILON, 34, Range::InRange)
        );
    }
}
