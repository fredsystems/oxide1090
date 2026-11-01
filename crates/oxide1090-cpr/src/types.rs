// Copyright (C) 2026 Fred Clausen
// SPDX-License-Identifier: GPL-3.0-or-later
//
// Derived from readsb's cpr.c and cpr.h, which carry:
//
// Part of readsb, a Mode-S/ADSB/TIS message decoder.
//
// cpr.c - Compact Position Reporting decoder and tests
//
// Copyright (c) 2019 Michael Wolf <michael@mictronics.de>
//
// This code is based on a detached fork of dump1090-fa.
//
// Copyright (c) 2014,2015 Oliver Jowett <oliver@mutability.co.uk>
//
// This file incorporates work covered by the following copyright and
// license:
//
// Copyright (C) 2012 by Salvatore Sanfilippo <antirez@gmail.com>
//
// All rights reserved. (BSD-style terms, as in readsb's cpr.c.)

//! The vocabulary of a CPR decode: which message is the latest, what kind of
//! position it is, and why a decode failed.

use std::error::Error;
use std::fmt;

/// Which of an even/odd CPR pair a decode uses (C's `fflag`: 0 is even, 1 is
/// odd).
///
/// For a global decode this is the *latest* message of the pair, the one whose
/// position is returned; for a relative decode it is the parity of the single
/// message being decoded.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CprParity {
    /// An even-format message (`fflag` 0).
    Even,
    /// An odd-format message (`fflag` 1).
    Odd,
}

impl CprParity {
    /// C's `fflag` value: 0 for even, 1 for odd.
    #[must_use]
    pub const fn as_c(self) -> i32 {
        match self {
            Self::Even => 0,
            Self::Odd => 1,
        }
    }
}

/// Whether a CPR position is airborne (360 degree zones) or surface (90 degree
/// zones). It is C's `surface` flag of `decodeCPRrelative`; the global decoders
/// are separate functions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CprKind {
    /// An airborne position (`surface` 0).
    Airborne,
    /// A surface position (`surface` 1).
    Surface,
}

impl CprKind {
    /// C's `surface` value: 0 for airborne, 1 for surface.
    #[must_use]
    pub const fn as_c(self) -> i32 {
        match self {
            Self::Airborne => 0,
            Self::Surface => 1,
        }
    }
}

/// Why a CPR decode produced no position.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CprError {
    /// The decode cannot be done with this input and may succeed later (C's
    /// `-1`): an even/odd pair that straddles a latitude zone boundary, or a
    /// relative decode whose result is more than half a cell from the
    /// reference.
    Retry,
    /// The decoded latitude is outside -90 to +90 (C's `-2`); only the global
    /// decoders report it.
    BadData,
}

impl CprError {
    /// C's return code: `-1` for [`Self::Retry`], `-2` for [`Self::BadData`].
    #[must_use]
    pub const fn as_c(self) -> i32 {
        match self {
            Self::Retry => -1,
            Self::BadData => -2,
        }
    }
}

impl fmt::Display for CprError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Retry => write!(
                f,
                "CPR position cannot be decoded from this input, try again with later data"
            ),
            Self::BadData => write!(f, "CPR decoded a latitude outside -90..=90 (bad data)"),
        }
    }
}

impl Error for CprError {}

#[cfg(test)]
mod tests {
    use super::{CprError, CprKind, CprParity};

    #[test]
    fn c_codes() {
        assert_eq!(CprParity::Even.as_c(), 0);
        assert_eq!(CprParity::Odd.as_c(), 1);
        assert_eq!(CprKind::Airborne.as_c(), 0);
        assert_eq!(CprKind::Surface.as_c(), 1);
        assert_eq!(CprError::Retry.as_c(), -1);
        assert_eq!(CprError::BadData.as_c(), -2);
    }

    #[test]
    fn display_messages_are_distinct_and_non_empty() {
        let retry = CprError::Retry.to_string();
        let bad = CprError::BadData.to_string();
        assert_ne!(retry, "");
        assert_ne!(bad, "");
        assert_ne!(retry, bad);
    }
}
