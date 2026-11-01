// Copyright (C) 2026 Fred Clausen
// SPDX-License-Identifier: GPL-3.0-or-later

//! Compact Position Reporting (CPR) decoding.
//!
//! This is the port of readsb's `cpr.c`, derived from that file and `cpr.h` and
//! carrying their original copyright notices (see the headers of the source
//! files in this crate). It decodes the 17-bit latitude and longitude fields
//! of ADS-B airborne and surface position messages into a position in degrees.
//!
//! - [`decode_cpr_airborne`] is the *global* decode of an airborne position
//!   from one even and one odd message.
//! - [`decode_cpr_surface`] is the global decode of a surface position from an
//!   even/odd pair, resolved against a reference position (surface CPR spans
//!   only 90 degrees, so the quadrant comes from the reference).
//! - [`decode_cpr_relative`] is the *local* decode of a single message
//!   (airborne or surface) against a reference position.
//!
//! Every function returns `Ok((latitude, longitude))` or a [`CprError`]. C
//! writes its output parameters only on success, so there is nothing to carry
//! on the error path. [`CprError::as_c`] gives C's return code (`-1` or `-2`).
//!
//! The decoder is pure `f64` arithmetic that uses only `floor`, `fmod`
//! (Rust's `%` on `f64`), and `fabs`, each of which is exact, and Rust never
//! fuses a multiply and an add. The results are therefore bit-for-bit those of
//! C readsb (built with `-std=c11`, where GCC does not contract either); the
//! differential test `tests/c_sweep.rs` checks that over a million inputs.
//!
//! `floor` and the conversion of its result to `int` are the inline,
//! bit-exact `oxide1090_conv::floor_f64` family rather than `f64::floor`,
//! which is a library call on the baseline x86-64 target. C's undefined
//! `(int)` of NaN or an out-of-range value is `oxide1090_cparse`'s
//! per-architecture result.
//!
//! Choosing the reference position, range checks against a receiver, and speed
//! checks are the tracker's business, not this crate's.
//!
//! # Examples
//!
//! ```
//! use oxide1090_cpr::{CprParity, decode_cpr_airborne};
//!
//! // An airborne even/odd pair near 51.69N 0.70E (readsb's `cprtests.c`).
//! let (lat, lon) = decode_cpr_airborne(80536, 9432, 61720, 9192, CprParity::Even)
//!     .expect("a valid pair");
//! assert!((lat - 51.686_646).abs() < 1e-6);
//! assert!((lon - 0.700_156).abs() < 1e-6);
//! ```

mod arith;
mod fmod;
mod global;
mod relative;
mod types;
mod zone;

pub use global::{decode_cpr_airborne, decode_cpr_surface};
pub use relative::decode_cpr_relative;
pub use types::{CprError, CprKind, CprParity};
