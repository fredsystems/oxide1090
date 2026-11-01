// Copyright (C) 2026 Fred Clausen
// SPDX-License-Identifier: GPL-3.0-or-later

//! The statistics decode updates as a side effect.

/// The counters decode writes (`Modes.stats_current`, which decode is the
/// only writer of for these members).
///
/// C keeps them in a global; here the caller owns them and passes them to
/// [`Decoder::decode`](crate::Decoder::decode).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct DecodeStats {
    /// Airborne position messages dropped by the CPR filter
    /// (`stats_current.cpr_filtered`). Written by the extended squitter
    /// decoder, which arrives in Task 03.9; nothing in the frame-level decode
    /// touches it.
    pub cpr_filtered: u64,
}
