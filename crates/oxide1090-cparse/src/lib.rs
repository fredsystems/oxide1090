// Copyright (C) 2026 Fred Clausen
// SPDX-License-Identifier: GPL-3.0-or-later

//! C-locale number parsing that matches glibc.
//!
//! readsb parses its command line with `strtol`, `strtoul`, `strtod`,
//! `atoi`, and `atof`, never calling `setlocale`. Their prefix-parsing,
//! saturation, and `errno` behaviour decide which arguments are accepted and
//! what they mean, so this crate reproduces them over `&[u8]` rather than
//! approximating them with Rust's parsers. `tests/glibc_oracle.rs` checks
//! every function against the C library on thousands of generated inputs.
//!
//! - [`strtol`], [`strtoll`], [`strtoul`]: integers in base 0 or `2..=36`.
//! - [`strtod`]: decimal and hexadecimal floats, `inf`, and `nan`.
//! - [`atoi`], [`atol`], [`atof`]: the `str`-to-number shorthands.
//! - [`c_double_to_i32_trunc`], [`c_double_to_i64_trunc`]: the float-to-integer
//!   casts C leaves undefined for NaN and out-of-range values, as the
//!   reference behaves on the current target.
//!
//! Each parsing function takes its input as a C string, ending at the first
//! NUL byte, and returns a [`Parsed`] value: the converted value, how many
//! bytes were consumed (glibc's `endptr - nptr`), and a [`Range`] standing
//! in for `errno`.
//!
//! # Examples
//!
//! ```
//! use oxide1090_cparse::{Range, strtol};
//!
//! let parsed = strtol(b"42 rest", 10);
//! assert_eq!(parsed.value, 42);
//! assert_eq!(parsed.consumed, 2);
//! assert_eq!(parsed.range, Range::InRange);
//! ```

mod bignum;
mod cast;
mod cursor;
mod decimal;
mod hexfloat;
mod integer;
mod parsed;
mod strtod;

pub use cast::{c_double_to_i32_trunc, c_double_to_i64_trunc};
pub use integer::{atoi, atol, strtol, strtoll, strtoul};
pub use parsed::{Parsed, Range};
pub use strtod::{atof, strtod};
