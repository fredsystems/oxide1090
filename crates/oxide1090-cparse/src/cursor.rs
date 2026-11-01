// Copyright (C) 2026 Fred Clausen
// SPDX-License-Identifier: GPL-3.0-or-later

//! A forward-only cursor over a C string held in a byte slice.

/// Largest exponent magnitude [`Cursor::take_exponent`] reports; longer
/// digit runs saturate here. Any exponent this large decides the result of
/// a conversion the same way, and the bound keeps later sums from
/// overflowing.
const EXPONENT_CAP: i64 = 1_000_000_000_000;

/// The value of an ASCII alphanumeric byte as a digit (`0`-`9`, then
/// `a`-`z` or `A`-`Z` from 10), or `None` for any other byte.
pub(crate) fn digit_value(byte: u8) -> Option<u32> {
    char::from(byte).to_digit(36)
}

/// The C-locale `isspace` set: space, `\t`, `\n`, `\v`, `\f`, `\r`.
pub(crate) const fn is_space(byte: u8) -> bool {
    matches!(byte, b' ' | b'\t' | b'\n' | 0x0b | 0x0c | b'\r')
}

/// A position in an input that is read as a C string: the input ends at its
/// first NUL byte, if it has one.
#[derive(Debug)]
pub(crate) struct Cursor<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> Cursor<'a> {
    /// A cursor at the start of `input`, truncated at the first NUL byte.
    pub(crate) fn new(input: &'a [u8]) -> Self {
        let end = input.iter().position(|&b| b == 0).unwrap_or(input.len());
        Self {
            bytes: input.get(..end).unwrap_or(input),
            pos: 0,
        }
    }

    /// The offset of the next unread byte.
    pub(crate) const fn pos(&self) -> usize {
        self.pos
    }

    /// Moves to `pos`, an offset previously obtained from [`Cursor::pos`].
    pub(crate) const fn set_pos(&mut self, pos: usize) {
        self.pos = pos;
    }

    /// The next unread byte.
    pub(crate) fn peek(&self) -> Option<u8> {
        self.peek_at(0)
    }

    /// The unread byte `offset` bytes ahead.
    pub(crate) fn peek_at(&self, offset: usize) -> Option<u8> {
        self.bytes.get(self.pos.saturating_add(offset)).copied()
    }

    /// Skips `count` bytes.
    pub(crate) const fn advance(&mut self, count: usize) {
        self.pos = self.pos.saturating_add(count);
    }

    /// The bytes from `start` (an earlier [`Cursor::pos`]) up to the
    /// current position.
    pub(crate) fn slice_from(&self, start: usize) -> &'a [u8] {
        self.bytes.get(start..self.pos).unwrap_or_default()
    }

    /// Skips leading `isspace` bytes.
    pub(crate) fn skip_space(&mut self) {
        while self.peek().is_some_and(is_space) {
            self.advance(1);
        }
    }

    /// Consumes an optional `+` or `-`; true when it was `-`.
    pub(crate) fn take_sign(&mut self) -> bool {
        let negative = self.peek() == Some(b'-');
        if negative || self.peek() == Some(b'+') {
            self.advance(1);
        }
        negative
    }

    /// Consumes `literal` if the input continues with it, comparing ASCII
    /// letters without regard to case. `literal` must be lower case.
    pub(crate) fn take_literal(&mut self, literal: &[u8]) -> bool {
        let matches = literal.iter().enumerate().all(|(offset, &want)| {
            self.peek_at(offset).map(|b| b.to_ascii_lowercase()) == Some(want)
        });
        if matches {
            self.advance(literal.len());
        }
        matches
    }

    /// Consumes a run of bytes satisfying `accept`; returns its length.
    pub(crate) fn take_while(&mut self, accept: impl Fn(u8) -> bool) -> usize {
        let start = self.pos;
        while self.peek().is_some_and(&accept) {
            self.advance(1);
        }
        self.pos - start
    }

    /// Consumes an exponent suffix: the letter `marker` (lower case, either
    /// case accepted), an optional sign, and at least one decimal digit.
    /// Returns its value, saturated to a very large magnitude. Leaves the
    /// cursor untouched, returning `None`, when the suffix is incomplete.
    pub(crate) fn take_exponent(&mut self, marker: u8) -> Option<i64> {
        if self.peek()?.to_ascii_lowercase() != marker {
            return None;
        }
        let mut offset = 1;
        let negative = self.peek_at(offset) == Some(b'-');
        if negative || self.peek_at(offset) == Some(b'+') {
            offset += 1;
        }
        self.peek_at(offset).filter(u8::is_ascii_digit)?;
        self.advance(offset);
        let mut magnitude: i64 = 0;
        while let Some(digit) = self.peek().filter(u8::is_ascii_digit) {
            magnitude = magnitude
                .saturating_mul(10)
                .saturating_add(i64::from(digit.wrapping_sub(b'0')))
                .min(EXPONENT_CAP);
            self.advance(1);
        }
        Some(if negative { -magnitude } else { magnitude })
    }
}

#[cfg(test)]
mod tests {
    use super::{Cursor, digit_value, is_space};

    #[test]
    fn digit_values_cover_both_cases_and_reject_the_rest() {
        assert_eq!(digit_value(b'0'), Some(0));
        assert_eq!(digit_value(b'9'), Some(9));
        assert_eq!(digit_value(b'a'), Some(10));
        assert_eq!(digit_value(b'Z'), Some(35));
        assert_eq!(digit_value(b'_'), None);
        assert_eq!(digit_value(0xe9), None);
    }

    #[test]
    fn space_is_the_c_locale_set() {
        for byte in [b' ', b'\t', b'\n', 0x0b, 0x0c, b'\r'] {
            assert!(is_space(byte), "{byte:#x}");
        }
        for byte in [0, b'a', b'0', 0x85, 0xa0] {
            assert!(!is_space(byte), "{byte:#x}");
        }
    }

    #[test]
    fn input_ends_at_the_first_nul() {
        let mut cursor = Cursor::new(b"12\x0034");
        assert_eq!(cursor.take_while(|b| b.is_ascii_digit()), 2);
        assert_eq!(cursor.peek(), None);
    }

    #[test]
    fn sign_and_space_are_consumed() {
        let mut cursor = Cursor::new(b" \t\x0b-5");
        cursor.skip_space();
        assert!(cursor.take_sign());
        assert_eq!(cursor.pos(), 4);
        let mut cursor = Cursor::new(b"+5");
        assert!(!cursor.take_sign());
        assert_eq!(cursor.pos(), 1);
    }

    #[test]
    fn literal_matches_case_insensitively_or_not_at_all() {
        let mut cursor = Cursor::new(b"InFx");
        assert!(!cursor.take_literal(b"infinity"));
        assert_eq!(cursor.pos(), 0);
        assert!(cursor.take_literal(b"inf"));
        assert_eq!(cursor.pos(), 3);
        assert!(!cursor.take_literal(b"x1"));
    }

    #[test]
    fn exponent_requires_a_digit_and_leaves_the_cursor_when_incomplete() {
        for text in [&b"e"[..], b"e+", b"e-x", b"x5", b""] {
            let mut cursor = Cursor::new(text);
            assert_eq!(cursor.take_exponent(b'e'), None, "{text:?}");
            assert_eq!(cursor.pos(), 0, "{text:?}");
        }
    }

    #[test]
    fn exponent_value_is_signed_and_saturates() {
        let mut cursor = Cursor::new(b"E-0042z");
        assert_eq!(cursor.take_exponent(b'e'), Some(-42));
        assert_eq!(cursor.pos(), 6);
        let mut cursor = Cursor::new(b"p+99999999999999999999999");
        assert_eq!(cursor.take_exponent(b'p'), Some(1_000_000_000_000));
    }

    #[test]
    fn slice_from_returns_the_consumed_bytes() {
        let mut cursor = Cursor::new(b"abc");
        cursor.advance(1);
        let start = cursor.pos();
        cursor.advance(2);
        assert_eq!(cursor.slice_from(start), b"bc");
        cursor.set_pos(0);
        assert_eq!(cursor.slice_from(start), b"");
    }
}
