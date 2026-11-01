// Copyright (C) 2026 Fred Clausen
// SPDX-License-Identifier: GPL-3.0-or-later

//! A two-generation hash filter of recently seen ICAO addresses.
//!
//! This is the port of readsb's `icao_filter.c` / `icao_filter.h`, derived
//! from those files and carrying their original copyright notices (see the
//! headers of the source files in this crate).
//!
//! [`IcaoFilter`] keeps two open-addressed, linear-probe tables of `u32`
//! addresses and switches between them to age entries out: [`IcaoFilter::add`]
//! writes the active table, [`IcaoFilter::test`] consults both, and
//! [`IcaoFilter::expire`], called periodically by the owner, retires the
//! active table to the "previous generation" and drops the generation before
//! it. An address therefore stays [`Membership::Present`] for between one and
//! two `expire` intervals after its last `add`.
//!
//! The crate keeps the C reference's table layout, probe order, and resize
//! thresholds step for step, so the filter's contents match the reference's
//! at every point of a call sequence. It has no clock and no locking: the
//! owner decides when to expire and is the filter's only user.

mod filter;
mod hash;

pub use filter::{IcaoFilter, Membership};
