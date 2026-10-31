// Copyright (C) 2026 Fred Clausen
// SPDX-License-Identifier: GPL-3.0-or-later

//! Pure-Rust local-time conversion for oxide1090's log timestamps.
//!
//! This crate exists so `oxide1090-log` (Task 01.9) can reproduce
//! readsb's `log_with_timestamp` output -- `localtime_r` plus
//! `strftime("%Y-%m-%d %T")` and `strftime("%Z")` (see `util.c`'s
//! `printTimestamp` in the readsb reference) -- without linking libc's
//! time functions, keeping `unsafe_code = "forbid"` intact workspace-wide.
//! [`TimeZone::from_env`] resolves the active zone once, matching
//! glibc's `TZ` precedence; [`TimeZone::local`] converts a Unix
//! timestamp to a [`LocalTime`] without allocating.
//!
//! # Scope
//!
//! - `TZif` ([RFC 8536](https://www.rfc-editor.org/rfc/rfc8536)) versions
//!   1, 2, and 3, preferring the 64-bit version-2+ data block when
//!   present.
//! - POSIX `TZ` strings, both as the `TZif` footer and as a `TZ` value
//!   with no backing file, including the `Jn` / `n` / `Mm.w.d` rule
//!   forms and quoted `<...>` abbreviations.
//! - Leap-second records in `TZif` files are read (to keep the parser's
//!   cursor aligned with what follows) and then discarded: glibc's
//!   `localtime_r` ignores them for every zone except the separate
//!   `right/` zoneinfo tree, which this crate does not resolve.
//!
//! # Examples
//!
//! ```
//! use oxide1090_tz::TimeZone;
//!
//! let tz = TimeZone::from_posix_tz("CET-1CEST,M3.5.0,M10.5.0/3")
//!     .expect("valid POSIX TZ string");
//!
//! // 2023-03-26T01:00:00Z: Europe/Berlin's spring-forward instant.
//! let before = tz.local(1_679_792_399);
//! assert_eq!(before.abbreviation, "CET");
//! let after = tz.local(1_679_792_400);
//! assert_eq!(after.abbreviation, "CEST");
//! assert_eq!(after.utc_offset_seconds, 7200);
//! ```

mod civil;
mod error;
mod posix;
mod reader;
mod tzif;
mod zone;

pub use civil::{civil_from_days, days_from_civil};
pub use error::TzError;
pub use zone::{FallbackReason, LocalTime, TimeZone};
