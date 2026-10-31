// Copyright (C) 2026 Fred Clausen
// SPDX-License-Identifier: GPL-3.0-or-later

//! The single error type every conversion in this crate returns on
//! failure.

use std::error::Error;
use std::fmt;

/// Why a checked or approximate numeric conversion failed.
///
/// There is exactly one error type for the whole crate: every fallible
/// conversion in [`crate::ValueFrom`] / [`crate::ApproxFrom`] (and their
/// mirrors `ValueInto` / `ApproxInto`, and the [`crate::ConvUtil`]
/// extension methods) returns `Result<Self, ConvError>`, so callers never
/// need to match on a per-conversion error enum.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConvError {
    /// The source value is below the target type's minimum representable
    /// value.
    NegOverflow,
    /// The source value is above the target type's maximum representable
    /// value.
    PosOverflow,
    /// The source value is NaN, which has no integer or narrower-float
    /// representation.
    NotANumber,
}

impl fmt::Display for ConvError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NegOverflow => {
                write!(
                    f,
                    "conversion failed: value is below the target type's minimum"
                )
            }
            Self::PosOverflow => {
                write!(
                    f,
                    "conversion failed: value is above the target type's maximum"
                )
            }
            Self::NotANumber => write!(f, "conversion failed: value is not a number (NaN)"),
        }
    }
}

impl Error for ConvError {}

#[cfg(test)]
mod tests {
    use super::ConvError;

    #[test]
    fn display_messages_are_distinct_and_non_empty() {
        let variants = [
            ConvError::NegOverflow,
            ConvError::PosOverflow,
            ConvError::NotANumber,
        ];
        let rendered: Vec<String> = variants.iter().map(ToString::to_string).collect();
        for message in &rendered {
            assert_ne!(message, "");
        }
        assert_ne!(rendered[0], rendered[1]);
        assert_ne!(rendered[1], rendered[2]);
        assert_ne!(rendered[0], rendered[2]);
    }

    #[test]
    fn implements_std_error() {
        fn assert_error<E: std::error::Error>() {}
        assert_error::<ConvError>();
    }

    #[test]
    fn is_copy_clone_eq() {
        let original = ConvError::PosOverflow;
        let copied = original;
        assert_eq!(original, copied);
        assert_eq!(original.clone(), ConvError::PosOverflow);
    }
}
