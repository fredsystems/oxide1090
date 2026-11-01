// Copyright (C) 2026 Fred Clausen
// SPDX-License-Identifier: GPL-3.0-or-later

//! Checked and explicit numeric conversions for oxide1090.
//!
//! `oxide1090-conv` is the workspace's in-house replacement for the
//! `conv2` crate (see `Documents/MASTER_PLAN.md`'s dependency-minimisation
//! policy): every numeric conversion in the workspace that is not
//! guaranteed lossless by the type system itself (plain `From` / `Into`)
//! goes through one of the two conversion traits here, and
//! `clippy::as_conversions` is denied everywhere else in the workspace.
//!
//! - [`ValueFrom`] / [`ValueInto`]: checked, lossless-or-error conversion
//!   between primitive integer types, and the handful of integer -> float
//!   conversions that happen to be exact.
//! - [`ApproxFrom`] / [`ApproxInto`]: approximate, scheme-selected
//!   conversion between floats and integers, and between float widths,
//!   where the conversion is inherently lossy and a rounding rule must be
//!   named explicitly. The available rounding markers are
//!   [`RoundToNearest`], [`RoundToNearestEven`], [`RoundToZero`],
//!   [`RoundDown`], and [`RoundUp`].
//! - [`ConvUtil`]: an extension trait for chaining either kind of
//!   conversion inline at a call site: `x.value_as::<T>()`,
//!   `x.approx_as::<T>()`, `x.approx_as_by::<T, Scheme>()`.
//!
//! - [`floor_f64`], [`floor_f64_to_i32`], [`integral_f64_to_i32`]: inline,
//!   exact `floor` and floor-to-`i32` conversions for hot paths on targets
//!   where `f64::floor` and `f64::trunc` are library calls.
//!
//! Every fallible conversion returns a `Result` whose error type is
//! [`ConvError`].
//!
//! # Examples
//!
//! ```
//! use oxide1090_conv::{ConvUtil, RoundToNearest};
//!
//! let count: u32 = 42;
//! let widened: i64 = count.value_as().expect("u32 always fits in i64");
//! assert_eq!(widened, 42);
//!
//! let altitude_ft: f64 = 37_000.7;
//! let rounded: i32 = altitude_ft
//!     .approx_as_by::<i32, RoundToNearest>()
//!     .expect("in range");
//! assert_eq!(rounded, 37_001);
//! ```

mod approx;
mod error;
mod float;
mod scheme;
mod util;
mod value;

pub use approx::{ApproxFrom, ApproxInto};
pub use error::ConvError;
pub use float::{floor_f64, floor_f64_to_i32, integral_f64_to_i32};
pub use scheme::{RoundDown, RoundToNearest, RoundToNearestEven, RoundToZero, RoundUp};
pub use util::ConvUtil;
pub use value::{ValueFrom, ValueInto};
