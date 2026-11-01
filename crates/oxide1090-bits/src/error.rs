// Copyright (C) 2026 Fred Clausen
// SPDX-License-Identifier: GPL-3.0-or-later

//! The error type for the runtime bit-extraction functions.

use core::fmt;

/// Why a runtime bit range (`getbit_at` / `getbits_at`) was rejected.
///
/// The const-generic [`getbit`](crate::getbit) / [`getbits`](crate::getbits)
/// reject the same conditions at compile time instead.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BitRangeError {
    /// A bit number of zero was given; bits are numbered from 1.
    ZeroBit,
    /// The last bit comes before the first bit.
    Reversed {
        /// The requested first bit.
        first: u32,
        /// The requested last bit.
        last: u32,
    },
    /// The range spans more than 32 bits, which does not fit the `u32` result.
    TooWide {
        /// The requested first bit.
        first: u32,
        /// The requested last bit.
        last: u32,
    },
    /// The range ends beyond the end of the buffer.
    PastEnd {
        /// The requested last bit.
        last: u32,
        /// The size of the buffer, in bits.
        len_bits: usize,
    },
}

impl fmt::Display for BitRangeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match *self {
            Self::ZeroBit => f.write_str("bit numbers start at 1, but bit 0 was requested"),
            Self::Reversed { first, last } => {
                write!(f, "last bit {last} comes before first bit {first}")
            }
            Self::TooWide { first, last } => {
                write!(f, "bits {first}..={last} span more than 32 bits")
            }
            Self::PastEnd { last, len_bits } => {
                write!(f, "bit {last} is past the end of a {len_bits}-bit buffer")
            }
        }
    }
}

impl std::error::Error for BitRangeError {}

#[cfg(test)]
mod tests {
    use super::BitRangeError;

    #[test]
    fn display_names_what_was_wrong() {
        assert_eq!(
            BitRangeError::ZeroBit.to_string(),
            "bit numbers start at 1, but bit 0 was requested"
        );
        assert_eq!(
            BitRangeError::Reversed { first: 9, last: 3 }.to_string(),
            "last bit 3 comes before first bit 9"
        );
        assert_eq!(
            BitRangeError::TooWide { first: 1, last: 40 }.to_string(),
            "bits 1..=40 span more than 32 bits"
        );
        assert_eq!(
            BitRangeError::PastEnd {
                last: 113,
                len_bits: 112
            }
            .to_string(),
            "bit 113 is past the end of a 112-bit buffer"
        );
    }

    #[test]
    fn is_a_std_error() {
        let error: &dyn std::error::Error = &BitRangeError::ZeroBit;
        assert!(error.source().is_none());
    }
}
