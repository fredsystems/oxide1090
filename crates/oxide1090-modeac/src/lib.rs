// Copyright (C) 2026 Fred Clausen
// SPDX-License-Identifier: GPL-3.0-or-later

//! Mode A/C: the Mode A to Mode C altitude tables, Mode A index packing,
//! and squawk conversion.
//!
//! This is the port of readsb's `mode_ac.c` and the Mode A helpers of
//! `track.h`, derived from those files and carrying their original copyright
//! notices (see the headers of the source files in this crate).
//!
//! A Mode A value is a 16-bit pattern `00:A4:A2:A1:00:B4:B2:B1:00:C4:C2:C1:00:D4:D2:D1`
//! (one octal digit per nibble). A Mode C value is a signed altitude in
//! multiples of 100 feet.
//!
//! - [`mode_a_to_mode_c`] and [`mode_c_to_mode_a`] are table lookups over
//!   [`MODE_A_TO_C_TABLE`] and [`MODE_C_TO_A_TABLE`], computed at compile
//!   time. Like C, [`mode_a_to_mode_c`] reports an invalid code as
//!   [`INVALID_ALTITUDE`] rather than as an `Option`, so call sites port
//!   one-to-one.
//! - [`mode_a_to_index`] and [`index_to_mode_a`] pack a Mode A value into a
//!   0-4095 index and back.
//! - [`squawk_hex_to_dec`] and [`squawk_dec_to_hex`] convert between the hex
//!   and decimal spellings of a squawk.
//!
//! `decodeModeAMessage` is not here: it fills in a decoded message, which is
//! the business of the layer above.

mod altitude;
mod index;
mod squawk;

pub use altitude::{
    INVALID_ALTITUDE, MODE_A_TO_C_TABLE, MODE_C_TO_A_TABLE, internal_mode_a_to_mode_c,
    mode_a_to_mode_c, mode_c_to_mode_a,
};
pub use index::{index_to_mode_a, mode_a_to_index};
pub use squawk::{squawk_dec_to_hex, squawk_hex_to_dec};
