// Copyright (C) 2026 Fred Clausen
// SPDX-License-Identifier: GPL-3.0-or-later

//! C's `fmod` for the operands CPR gives it, evaluated inline.
//!
//! Rust's `%` on `f64` is a call to `fmod`, and on the baseline x86-64 target
//! that is `compiler_builtins`' routine, not glibc's. A call also forces every
//! live vector register to the stack, which costs more than the remainder
//! itself when the quotient is small, as it is for CPR (a position divided by
//! a zone width: a quotient of a few dozen at most).
//!
//! # Why the result is exact
//!
//! Write `A = |a| = ma * 2^ka` and `B = |b| = mb * 2^kb`, with `ma` and `mb`
//! the 53-bit integer mantissas (implicit bit included) of normal numbers and
//! `s = ka - kb >= 0`. The remainder is then
//! `fmod(A, B) = ((ma << s) mod mb) * 2^kb`, an integer remainder scaled by a
//! power of two. `ma << s` fits a `u64` when `s <= 11`, `(ma << s) mod mb` is
//! below `2^53` so it converts to `f64` exactly, and multiplying by a power of
//! two is exact while the product stays normal (the divisor limits below keep
//! it so).
//!
//! A dividend below the divisor is returned as it is, which is also what
//! `fmod` returns (including for `-0.0`). Otherwise the shift is computed from
//! the exponents and must be at most 11; the cheap `A < 4096 * B` test only
//! screens out the large quotients early. The result takes the sign of `a`,
//! including for a zero: `fmod(-360.0, 360.0)` is `-0.0`.
//!
//! Anything else (NaN, infinity, a zero, subnormal or extreme divisor, a
//! larger shift) takes `%`, so the result is bit-for-bit `fmod`'s for every
//! input.

use oxide1090_conv::{ApproxFrom, RoundToNearestEven};

/// The smallest and largest divisor magnitudes taken inline: normal numbers,
/// far from overflow.
const DIVISOR_MIN: f64 = 1.0e-60;
const DIVISOR_MAX: f64 = 1.0e60;

/// The most bits the dividend's exponent may exceed the divisor's by (the
/// shifted 53-bit mantissa then fits a `u64`).
const MAX_SHIFT: u64 = 11;

const MANTISSA_MASK: u64 = 0x000f_ffff_ffff_ffff;
const IMPLICIT_BIT: u64 = 0x0010_0000_0000_0000;

/// C's `fmod(a, b)`, bit-for-bit, inline when the exponents are close.
#[inline]
pub(crate) fn fmod(a: f64, b: f64) -> f64 {
    let abs_a = a.abs();
    let abs_b = b.abs();
    // Each comparison is false for NaN.
    if (DIVISOR_MIN..=DIVISOR_MAX).contains(&abs_b) && abs_a < abs_b * 4096.0 {
        if abs_a < abs_b {
            return a;
        }
        let a_bits = abs_a.to_bits();
        let b_bits = abs_b.to_bits();
        let shift = (a_bits >> 52) - (b_bits >> 52);
        let a_mantissa = (a_bits & MANTISSA_MASK) | IMPLICIT_BIT;
        let b_mantissa = (b_bits & MANTISSA_MASK) | IMPLICIT_BIT;
        if shift <= MAX_SHIFT {
            let remainder = (a_mantissa << shift) % b_mantissa;
            if let Ok(scaled) = <f64 as ApproxFrom<u64, RoundToNearestEven>>::approx_from(remainder)
            {
                // `b`'s unit in the last place, a power of two.
                let unit = f64::from_bits((b_bits & 0x7ff0_0000_0000_0000) - (52 << 52));
                return (scaled * unit).copysign(a);
            }
        }
    }
    a % b
}

#[cfg(test)]
mod tests {
    use super::fmod;

    struct XorShift(u64);

    impl XorShift {
        const fn next(&mut self) -> u64 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            self.0
        }

        /// Uniform in `0..bound`.
        fn below(&mut self, bound: u32) -> u32 {
            u32::try_from(self.next() % u64::from(bound)).unwrap_or(0)
        }

        /// Uniform in `[0, 1)`, 52 bits.
        fn unit(&mut self) -> f64 {
            f64::from_bits(0x3ff0_0000_0000_0000 | (self.next() >> 12)) - 1.0
        }
    }

    fn assert_matches_c(a: f64, b: f64) {
        let expected = a % b;
        let actual = fmod(a, b);
        assert_eq!(
            actual.to_bits(),
            expected.to_bits(),
            "fmod({a:?}, {b:?}) = {actual:?}, `%` = {expected:?}"
        );
    }

    /// Every divisor CPR uses: the latitude zone heights and `span / n` for
    /// every longitude zone count `n`.
    fn cpr_divisors() -> Vec<f64> {
        let mut divisors = vec![
            360.0 / 60.0,
            360.0 / 59.0,
            90.0 / 60.0,
            90.0 / 59.0,
            360.0,
            90.0,
        ];
        for n in 1..=59_u32 {
            divisors.push(360.0 / f64::from(n));
            divisors.push(90.0 / f64::from(n));
        }
        divisors
    }

    #[test]
    fn matches_on_cpr_divisors_and_typical_operands() {
        let mut rng = XorShift(0x9E37_79B9_7F4A_7C15);
        for b in cpr_divisors() {
            for _ in 0..2_000 {
                let a = rng.unit().mul_add(800.0, -400.0);
                assert_matches_c(a, b);
                assert_matches_c(a, -b);
            }
            // Whole degrees and CPR cell fractions.
            for degrees in -720..=720_i32 {
                assert_matches_c(f64::from(degrees), b);
                assert_matches_c(f64::from(degrees) / 131_072.0, b);
            }
        }
    }

    #[test]
    fn signed_zeros_and_zero_remainders_keep_the_dividends_sign() {
        for b in cpr_divisors() {
            assert_matches_c(0.0, b);
            assert_matches_c(-0.0, b);
            assert_matches_c(0.0, -b);
            assert_matches_c(-0.0, -b);
        }
        assert_eq!(fmod(-360.0, 360.0).to_bits(), (-0.0_f64).to_bits());
        assert_eq!(fmod(360.0, 360.0).to_bits(), 0.0_f64.to_bits());
        assert_eq!(fmod(-6.0, 6.0).to_bits(), (-0.0_f64).to_bits());
        assert_eq!(fmod(-12.0, 6.0).to_bits(), (-0.0_f64).to_bits());
        assert_eq!(fmod(12.0, -6.0).to_bits(), 0.0_f64.to_bits());
    }

    #[test]
    fn exact_multiples_and_their_neighbours() {
        for b in cpr_divisors() {
            for k in -70..=70_i32 {
                let multiple = f64::from(k) * b;
                let mut up = multiple;
                let mut down = multiple;
                for _ in 0..8 {
                    assert_matches_c(up, b);
                    assert_matches_c(down, b);
                    assert_matches_c(up, -b);
                    assert_matches_c(down, -b);
                    up = up.next_up();
                    down = down.next_down();
                }
            }
        }
    }

    #[test]
    fn shift_limit_neighbourhood() {
        for (b, limit) in [1.0, 6.0, 360.0 / 59.0, 0.1, 1.0e-3]
            .into_iter()
            .flat_map(|b| [2_048.0, 4_096.0, 8_192.0, 2_147_483_648.0].map(|limit| (b, limit)))
        {
            let edge = b * limit;
            let mut up = edge;
            let mut down = edge;
            for _ in 0..16 {
                assert_matches_c(up, b);
                assert_matches_c(down, b);
                assert_matches_c(-up, b);
                assert_matches_c(-down, b);
                up = up.next_up();
                down = down.next_down();
            }
            assert_matches_c(edge * 0.5, b);
            assert_matches_c(edge * 2.0, b);
        }
    }

    #[test]
    fn non_finite_and_extreme_operands_take_the_fallback() {
        let values = [
            0.0,
            -0.0,
            1.0,
            -1.0,
            6.0,
            360.0 / 59.0,
            f64::NAN,
            f64::from_bits(0xfff8_0000_0000_0123),
            f64::INFINITY,
            f64::NEG_INFINITY,
            f64::MAX,
            f64::MIN,
            f64::MIN_POSITIVE,
            -f64::MIN_POSITIVE,
            f64::from_bits(1),
            f64::from_bits(0x000f_ffff_ffff_ffff),
            1.0e-60,
            1.0e60,
            1.0e61,
            1.0e-61,
            1.0e300,
            1.0e-300,
        ];
        for a in values {
            for b in values {
                assert_matches_c(a, b);
                assert_matches_c(-a, b);
            }
        }
    }

    #[test]
    fn matches_on_five_million_random_pairs() {
        let mut rng = XorShift(0xD1B5_4A32_D192_ED03);
        let divisors = cpr_divisors();
        let divisors_len = u32::try_from(divisors.len()).unwrap_or(1);
        for round in 0..5_000_000_u32 {
            let (a, b) = match round % 5 {
                // A CPR divisor and a position-like operand.
                0 => {
                    let index = usize::try_from(rng.below(divisors_len)).unwrap_or(0);
                    let b = divisors.get(index).copied().unwrap_or(6.0);
                    (rng.unit().mul_add(800.0, -400.0), b)
                }
                // A near-multiple of a random divisor.
                1 => {
                    let b = rng.unit().mul_add(1.0e3, 1.0e-3);
                    let k = f64::from(rng.below(4_000_000));
                    let fraction = rng.unit() * b;
                    let a = k.mul_add(
                        b,
                        if rng.next() & 1 == 0 {
                            fraction
                        } else {
                            -fraction
                        },
                    );
                    (if rng.next() & 2 == 0 { a } else { -a }, b)
                }
                // Random mantissas and signs, the dividend's exponent within a
                // few of the divisor's (a quotient from 0 to a few thousands).
                2 => {
                    let b_bits = rng.next();
                    let exponent = (b_bits >> 52) & 0x7ff;
                    let a_exponent = (exponent + rng.next() % 14).saturating_sub(2) & 0x7ff;
                    let a_bits = (rng.next() & 0x800f_ffff_ffff_ffff) | (a_exponent << 52);
                    (f64::from_bits(a_bits), f64::from_bits(b_bits))
                }
                // The same with a divisor kept in the inline range.
                3 => {
                    let exponent = 1023 - 150 + rng.next() % 300;
                    let b_bits = (rng.next() & 0x800f_ffff_ffff_ffff) | (exponent << 52);
                    let a_exponent = (exponent + rng.next() % 40).saturating_sub(3);
                    let a_bits = (rng.next() & 0x800f_ffff_ffff_ffff) | (a_exponent << 52);
                    (f64::from_bits(a_bits), f64::from_bits(b_bits))
                }
                // Fully random bit patterns.
                _ => (f64::from_bits(rng.next()), f64::from_bits(rng.next())),
            };
            assert_matches_c(a, b);
        }
    }
}
