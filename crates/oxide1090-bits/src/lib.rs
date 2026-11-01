// Copyright (C) 2026 Fred Clausen
// SPDX-License-Identifier: GPL-3.0-or-later

//! Mode S bit-field extraction over fixed-size message buffers.
//!
//! This is the port of readsb's `getbit` / `getbits` / `modesMessageLenByType`
//! helpers from `mode_s.h`, derived from that file and carrying its original
//! copyright notices (see the headers of the source files in this crate).
//!
//! Bit numbers are **1-based and MSB-first**, as in the Mode S specifications:
//! bit 1 is the most significant bit of byte 0.
//!
//! - [`getbit`] / [`getbits`] take their positions as const generics. The C
//!   `assert`s become compile-time checks: an invalid range (`FIRST` of 0,
//!   `LAST < FIRST`, a range wider than 32 bits, or a `LAST` past the end of
//!   the buffer) **fails to compile**, so the hot path carries no check and
//!   cannot panic.
//! - [`getbit_at`] / [`getbits_at`] take computed positions and return a
//!   [`BitRangeError`] instead.
//! - [`me_field`] / [`mb_field`] return bytes 4..11 of a long frame, and
//!   [`modes_message_len_by_type`] gives the frame length for a downlink
//!   format.
//!
//! The crate does no decoding of its own and allocates nothing.

mod error;
mod extract;
mod frame;

pub use error::BitRangeError;
pub use extract::{getbit, getbit_at, getbits, getbits_at};
pub use frame::{mb_field, me_field, modes_message_len_by_type};
