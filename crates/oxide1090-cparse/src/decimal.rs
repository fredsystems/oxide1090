// Copyright (C) 2026 Fred Clausen
// SPDX-License-Identifier: GPL-3.0-or-later

//! The decimal form of `strtod`: scanning the prefix, converting it with
//! correct rounding, and deciding when glibc reports `ERANGE`.

use crate::bignum::BigUint;
use crate::cursor::Cursor;
use crate::parsed::Range;

/// Significant digits kept when deciding exactness. A subnormal `f64` has at
/// most 767 significant decimal digits, so a longer mantissa never needs
/// more than one further digit marking that something nonzero was dropped.
const MAX_SIGNIFICANT_DIGITS: usize = 800;

/// `f64::MIN_POSITIVE`'s bit pattern: the smallest normal number.
const MIN_NORMAL_BITS: u64 = 1 << 52;

/// `f64`'s infinity bit pattern.
const INFINITY_BITS: u64 = 0x7ff0_0000_0000_0000;

/// A scanned decimal prefix (digits, optional point, optional exponent),
/// without its sign.
#[derive(Debug)]
pub(crate) struct Decimal<'a> {
    /// The whole prefix, mantissa and exponent.
    text: &'a [u8],
    /// The length of the mantissa part of `text`.
    mantissa_len: usize,
    /// The value after the exponent letter, or 0 when there is none.
    exponent: i64,
}

impl<'a> Decimal<'a> {
    /// Scans `digits [. digits] [e [sign] digits]` with at least one mantissa
    /// digit; an incomplete exponent is left unconsumed. `None`, with the
    /// cursor where it began, when there is no mantissa digit.
    pub(crate) fn scan(cursor: &mut Cursor<'a>) -> Option<Self> {
        let start = cursor.pos();
        let mut digits = cursor.take_while(|b| b.is_ascii_digit());
        if cursor.peek() == Some(b'.') {
            cursor.advance(1);
            digits += cursor.take_while(|b| b.is_ascii_digit());
        }
        if digits == 0 {
            cursor.set_pos(start);
            return None;
        }
        let mantissa_len = cursor.slice_from(start).len();
        let exponent = cursor.take_exponent(b'e').unwrap_or(0);
        Some(Self {
            text: cursor.slice_from(start),
            mantissa_len,
            exponent,
        })
    }

    /// The correctly rounded magnitude and glibc's range outcome.
    pub(crate) fn convert(&self) -> (f64, Range) {
        let Ok(text) = std::str::from_utf8(self.text) else {
            return (0.0, Range::InRange);
        };
        let Ok(magnitude) = text.parse::<f64>() else {
            return (0.0, Range::InRange);
        };
        (magnitude, self.range_of(magnitude))
    }

    /// glibc reports `ERANGE` for an infinite result, and for a tiny result
    /// (judged after rounding to 53 bits, as on x86 and aarch64) that is not
    /// exact. `magnitude` is this prefix correctly rounded.
    fn range_of(&self, magnitude: f64) -> Range {
        let bits = magnitude.to_bits();
        if bits >= INFINITY_BITS {
            return Range::Overflow;
        }
        if bits > MIN_NORMAL_BITS {
            return Range::InRange;
        }
        let Some((digits, scale)) = self.significant_digits() else {
            return Range::InRange;
        };
        if bits == 0 {
            return Range::Underflow;
        }
        let Ok(places) = usize::try_from(scale.saturating_neg()) else {
            return Range::InRange;
        };
        let mut value = BigUint::from_decimal_digits(&digits);
        if bits == MIN_NORMAL_BITS {
            // Rounds to the smallest normal number. It counts as tiny only
            // below 2^-1022 - 2^-1076, the point where 53-bit rounding still
            // stays under 2^-1022; compare value * 2^1076 with
            // (2^54 - 1) * 10^places.
            value.shl(1076);
            let mut threshold = BigUint::from_u64((1 << 54) - 1);
            threshold.mul_pow10(places);
            return if value < threshold {
                Range::Underflow
            } else {
                Range::InRange
            };
        }
        // Subnormal, equal to bits * 2^-1074: exact only if
        // value * 2^1074 == bits * 10^places.
        value.shl(1074);
        let mut exact = BigUint::from_u64(bits);
        exact.mul_pow10(places);
        if value == exact {
            Range::InRange
        } else {
            Range::Underflow
        }
    }

    /// The mantissa as nonzero-leading decimal digits `D` and a scale such
    /// that the value is `D * 10^scale` for every comparison against a number
    /// of at most 767 significant digits: long mantissas are cut at
    /// `MAX_SIGNIFICANT_DIGITS` digits, with one trailing `1` standing for a
    /// nonzero tail. `None` when the mantissa is zero.
    fn significant_digits(&self) -> Option<(Vec<u32>, i64)> {
        let mantissa = self.text.get(..self.mantissa_len).unwrap_or_default();
        let mut digits: Vec<u32> = Vec::new();
        let mut fraction_len: i64 = 0;
        let mut seen_point = false;
        let mut dropped: i64 = 0;
        let mut tail_nonzero = false;
        for &byte in mantissa {
            if byte == b'.' {
                seen_point = true;
                continue;
            }
            let digit = u32::from(byte.wrapping_sub(b'0'));
            if seen_point {
                fraction_len += 1;
            }
            if digits.is_empty() && digit == 0 {
                continue;
            }
            if digits.len() < MAX_SIGNIFICANT_DIGITS {
                digits.push(digit);
            } else {
                dropped += 1;
                tail_nonzero |= digit != 0;
            }
        }
        if digits.is_empty() {
            return None;
        }
        let mut scale = self
            .exponent
            .saturating_sub(fraction_len)
            .saturating_add(dropped);
        if tail_nonzero {
            digits.push(1);
            scale = scale.saturating_sub(1);
        }
        Some((digits, scale))
    }
}

#[cfg(test)]
mod tests {
    use super::Decimal;
    use crate::cursor::Cursor;
    use crate::parsed::Range;

    fn scan(text: &str) -> Option<(usize, f64, Range)> {
        let mut cursor = Cursor::new(text.as_bytes());
        let decimal = Decimal::scan(&mut cursor)?;
        let (value, range) = decimal.convert();
        Some((cursor.pos(), value, range))
    }

    #[test]
    fn scans_each_decimal_shape() {
        assert_eq!(scan("12"), Some((2, 12.0, Range::InRange)));
        assert_eq!(scan("1."), Some((2, 1.0, Range::InRange)));
        assert_eq!(scan(".5"), Some((2, 0.5, Range::InRange)));
        assert_eq!(scan("1.5e2x"), Some((5, 150.0, Range::InRange)));
        assert_eq!(scan("1.e1"), Some((4, 10.0, Range::InRange)));
        assert_eq!(scan("1E+0001"), Some((7, 10.0, Range::InRange)));
        assert_eq!(scan("007"), Some((3, 7.0, Range::InRange)));
    }

    #[test]
    fn incomplete_exponent_is_left_unconsumed() {
        assert_eq!(scan("1e"), Some((1, 1.0, Range::InRange)));
        assert_eq!(scan("1e+"), Some((1, 1.0, Range::InRange)));
        assert_eq!(scan("1e-x"), Some((1, 1.0, Range::InRange)));
        assert_eq!(scan("1e+-3"), Some((1, 1.0, Range::InRange)));
    }

    #[test]
    fn no_mantissa_digit_is_no_conversion() {
        for text in ["", ".", ".e1", "e5", "x", "-1"] {
            let mut cursor = Cursor::new(text.as_bytes());
            assert!(Decimal::scan(&mut cursor).is_none(), "{text:?}");
            assert_eq!(cursor.pos(), 0, "{text:?}");
        }
    }

    #[test]
    fn overflow_is_infinite_with_overflow_range() {
        let (consumed, value, range) = scan("1e400").expect("scans");
        assert_eq!(
            (consumed, value, range),
            (5, f64::INFINITY, Range::Overflow)
        );
        let (_, value, range) = scan("1.7976931348623159e308").expect("scans");
        assert_eq!((value, range), (f64::INFINITY, Range::Overflow));
        let (_, value, range) = scan("1.7976931348623157e308").expect("scans");
        assert_eq!((value, range), (f64::MAX, Range::InRange));
        let (_, value, range) = scan("1e99999999999999999999").expect("scans");
        assert_eq!((value, range), (f64::INFINITY, Range::Overflow));
    }

    #[test]
    fn tiny_inexact_results_underflow() {
        assert_eq!(scan("1e-330"), Some((6, 0.0, Range::Underflow)));
        assert_eq!(scan("2e-324"), Some((6, 0.0, Range::Underflow)));
        assert_eq!(scan("4.9e-324"), Some((8, 5e-324, Range::Underflow)));
        assert_eq!(scan("1e-310"), Some((6, 1e-310, Range::Underflow)));
        let (_, value, range) = scan("1e-99999999999999999999").expect("scans");
        assert_eq!((value, range), (0.0, Range::Underflow));
    }

    #[test]
    fn exact_subnormals_and_zeros_are_in_range() {
        assert_eq!(scan("0"), Some((1, 0.0, Range::InRange)));
        assert_eq!(scan("0e-99999999999"), Some((14, 0.0, Range::InRange)));
        assert_eq!(scan("0.000e-500"), Some((10, 0.0, Range::InRange)));
        // 2^-1074, exactly.
        let exact = format!("{:.1100}", f64::from_bits(1));
        assert_eq!(
            scan(&exact).map(|(_, v, r)| (v.to_bits(), r)),
            Some((1, Range::InRange))
        );
        let inexact = format!("{exact}0001");
        assert_eq!(
            scan(&inexact).map(|(_, v, r)| (v.to_bits(), r)),
            Some((1, Range::Underflow))
        );
    }

    #[test]
    fn smallest_normal_underflows_only_below_the_53_bit_threshold() {
        let exact = format!("{:.1100}", f64::MIN_POSITIVE);
        assert_eq!(
            scan(&exact).map(|(_, v, r)| (v.to_bits(), r)),
            Some((1 << 52, Range::InRange))
        );
        let above = format!("{exact}0001");
        assert_eq!(
            scan(&above).map(|(_, v, r)| (v.to_bits(), r)),
            Some((1 << 52, Range::InRange))
        );
        let largest_subnormal = format!("{:.1100}", f64::from_bits((1 << 52) - 1));
        assert_eq!(
            scan(&largest_subnormal).map(|(_, v, r)| (v.to_bits(), r)),
            Some(((1 << 52) - 1, Range::InRange))
        );
        // Just below 2^-1022: inexact, and tiny even after 53-bit rounding.
        let (_, value, range) = scan("2.2250738585072011e-308").expect("scans");
        assert_eq!((value.to_bits(), range), ((1 << 52) - 1, Range::Underflow));
    }

    #[test]
    fn long_mantissas_keep_exactness_decisions() {
        let zeros = "0".repeat(2000);
        let text = format!("0.{zeros}1e1700");
        let (_, value, range) = scan(&text).expect("scans");
        assert_eq!(
            (value.to_bits(), range),
            (1e-301_f64.to_bits(), Range::InRange)
        );
        let digits = "1".repeat(1500);
        let text = format!("{digits}e-1810");
        let (_, value, range) = scan(&text).expect("scans");
        assert!(value > 0.0 && value < f64::MIN_POSITIVE, "{value:e}");
        assert_eq!(range, Range::Underflow);
    }
}
