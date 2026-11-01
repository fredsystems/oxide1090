// Copyright (C) 2026 Fred Clausen
// SPDX-License-Identifier: GPL-3.0-or-later

//! The few unsigned big-integer operations the decimal underflow check
//! needs: build from digits, multiply by a power of ten, shift left, and
//! compare.

use std::cmp::Ordering;

/// Splits a `u64` into its low 32 bits and the remaining high bits.
const fn split(wide: u64) -> (u32, u64) {
    let [a, b, c, d, ..] = wide.to_le_bytes();
    (u32::from_le_bytes([a, b, c, d]), wide >> 32)
}

/// An unsigned integer of arbitrary size, stored as little-endian 32-bit
/// limbs with no leading (high) zero limb.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct BigUint {
    limbs: Vec<u32>,
}

impl BigUint {
    /// The value of the decimal digits `digits` (each `0..=9`, most
    /// significant first).
    pub(crate) fn from_decimal_digits(digits: &[u32]) -> Self {
        let mut value = Self { limbs: Vec::new() };
        for &digit in digits {
            value.mul_small(10);
            value.add_small(digit);
        }
        value
    }

    /// The value `value`.
    pub(crate) fn from_u64(value: u64) -> Self {
        let (low, high) = split(value);
        let mut result = Self {
            limbs: vec![low, u32::try_from(high).unwrap_or_default()],
        };
        result.trim();
        result
    }

    fn trim(&mut self) {
        while self.limbs.last() == Some(&0) {
            self.limbs.pop();
        }
    }

    fn mul_small(&mut self, factor: u32) {
        let mut carry = 0_u64;
        for limb in &mut self.limbs {
            let (low, high) = split(u64::from(*limb) * u64::from(factor) + carry);
            *limb = low;
            carry = high;
        }
        if carry != 0 {
            self.limbs.push(u32::try_from(carry).unwrap_or_default());
        }
        self.trim();
    }

    fn add_small(&mut self, addend: u32) {
        let mut carry = u64::from(addend);
        for limb in &mut self.limbs {
            if carry == 0 {
                return;
            }
            let (low, high) = split(u64::from(*limb) + carry);
            *limb = low;
            carry = high;
        }
        if carry != 0 {
            self.limbs.push(u32::try_from(carry).unwrap_or_default());
        }
    }

    /// Multiplies by `10^exponent`.
    pub(crate) fn mul_pow10(&mut self, exponent: usize) {
        for _ in 0..exponent / 9 {
            self.mul_small(1_000_000_000);
        }
        self.mul_small(10_u32.pow(u32::try_from(exponent % 9).unwrap_or_default()));
    }

    /// Multiplies by `2^bits`.
    pub(crate) fn shl(&mut self, bits: usize) {
        if self.limbs.is_empty() {
            return;
        }
        let bit_shift = bits % 32;
        let mut carry = 0_u32;
        if bit_shift != 0 {
            for limb in &mut self.limbs {
                let next_carry = *limb >> (32 - bit_shift);
                *limb = (*limb << bit_shift) | carry;
                carry = next_carry;
            }
            if carry != 0 {
                self.limbs.push(carry);
            }
        }
        let zero_limbs = bits / 32;
        self.limbs.splice(0..0, std::iter::repeat_n(0, zero_limbs));
    }
}

impl Ord for BigUint {
    fn cmp(&self, other: &Self) -> Ordering {
        self.limbs
            .len()
            .cmp(&other.limbs.len())
            .then_with(|| self.limbs.iter().rev().cmp(other.limbs.iter().rev()))
    }
}

impl PartialOrd for BigUint {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

#[cfg(test)]
mod tests {
    use super::BigUint;
    use std::cmp::Ordering;

    fn digits(text: &str) -> BigUint {
        let digits: Vec<u32> = text.chars().filter_map(|c| c.to_digit(10)).collect();
        BigUint::from_decimal_digits(&digits)
    }

    #[test]
    fn decimal_digits_match_u64() {
        assert_eq!(digits("0"), BigUint::from_u64(0));
        assert_eq!(digits("0042"), BigUint::from_u64(42));
        assert_eq!(digits("4294967296"), BigUint::from_u64(1 << 32));
        assert_eq!(digits("18446744073709551615"), BigUint::from_u64(u64::MAX));
    }

    #[test]
    fn shift_matches_u64_arithmetic() {
        for (value, bits) in [
            (1_u64, 0_usize),
            (1, 31),
            (1, 32),
            (3, 33),
            (0xdead_beef, 20),
        ] {
            let mut big = BigUint::from_u64(value);
            big.shl(bits);
            let mut expected = BigUint::from_u64(value);
            for _ in 0..bits {
                expected.mul_small(2);
            }
            assert_eq!(big, expected, "{value} << {bits}");
        }
        let mut zero = BigUint::from_u64(0);
        zero.shl(100);
        assert_eq!(zero, BigUint::from_u64(0));
    }

    #[test]
    fn power_of_ten_multiplication() {
        for exponent in [0_usize, 1, 8, 9, 10, 18, 25] {
            let mut big = BigUint::from_u64(7);
            big.mul_pow10(exponent);
            let text = format!("7{}", "0".repeat(exponent));
            assert_eq!(big, digits(&text), "7e{exponent}");
        }
    }

    #[test]
    fn ordering_compares_magnitude() {
        assert_eq!(digits("10").cmp(&digits("9")), Ordering::Greater);
        assert_eq!(
            digits("4294967296").cmp(&digits("4294967295")),
            Ordering::Greater
        );
        assert_eq!(
            digits("12345678901234567890").cmp(&digits("12345678901234567890")),
            Ordering::Equal
        );
        assert_eq!(digits("1").partial_cmp(&digits("2")), Some(Ordering::Less));
        assert_eq!(digits("0").cmp(&digits("1")), Ordering::Less);
    }
}
