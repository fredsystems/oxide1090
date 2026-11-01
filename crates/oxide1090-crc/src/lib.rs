// Copyright (C) 2026 Fred Clausen
// SPDX-License-Identifier: GPL-3.0-or-later

//! The Mode S CRC: checksum, syndrome error-correction tables, and
//! bit-error repair.
//!
//! This is the port of readsb's `crc.c` / `crc.h`, derived from those files
//! and carrying their original copyright notices (see the headers of the
//! source files in this crate).
//!
//! - [`modes_checksum`] computes the 24-bit syndrome of a message
//!   ([`MessageBits::Short`] or [`MessageBits::Long`]) in a 14-byte buffer.
//!   [`CRC_TABLE`] is the byte lookup table it uses, computed at compile time.
//! - [`CrcTables::new`] builds, eagerly and once, the sorted syndrome tables
//!   for an [`ErrorCorrection`] level; [`CrcTables::diagnose`] looks a
//!   syndrome up and [`fix_bit_errors`] applies the result to a message.
//!
//! The crate makes no decode decisions: which downlink formats accept a
//! correction, and the policy around ICAO addresses, belong to the caller.

mod build;
mod checksum;
mod error_info;
mod syndrome_index;
mod tables;

pub use checksum::{CRC_TABLE, MessageBits, modes_checksum, single_bit_syndromes};
pub use error_info::{ErrorInfo, MAX_BIT_ERRORS, NO_ERRORS, fix_bit_errors};
pub use tables::{CrcTables, ErrorCorrection};
