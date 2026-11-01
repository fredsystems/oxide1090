// Copyright (C) 2026 Fred Clausen
// SPDX-License-Identifier: GPL-3.0-or-later

//! Comm-B (DF20/DF21 `MB` field) BDS register inference and decoding.
//!
//! A Comm-B reply carries a 56-bit `MB` field whose meaning depends on which
//! BDS register was requested, and the reply does not say which. This crate
//! is the port of readsb's `comm_b.c` (minus `checkAcasRaValid`, which only
//! tracking and JSON output call): it scores the payload against nine
//! candidate formats and, if one wins outright, decodes it into the
//! [`ModesMessage`](oxide1090_modes_message::ModesMessage).
//!
//! - [`decode_comm_b`] is `decodeCommB`: the whole inference, writing the
//!   winner's fields and [`ModesMessage::commb_format`](oxide1090_modes_message::ModesMessage::commb_format).
//! - [`candidate_scores`] exposes each candidate's score, which the
//!   differential test compares against the C reference.
//!
//! # Fidelity to C
//!
//! The decoders follow `comm_b.c` register by register. Where C writes a
//! `float`, this crate uses `f32`, and where C writes a `double`, `f64`, with
//! the same operation order and the same points where a `double` expression
//! is narrowed on assignment: the audit measured that using `double` for
//! Comm-B's `float` locals changes stored values. `tan`, `pow`, and `exp` are
//! std's `f64::tan`, `f64::powf`, and `f64::exp`, which call the same glibc
//! libm on `*-linux-gnu` that the C reference links; `sqrt` and `fabs` are
//! IEEE-exact.
//!
//! The decoders read only the message's own fields: `mb`, `dr`,
//! `correctedbits`, the DF20 altitude (`baro_alt*`, consulted by BDS 6,0 only)
//! and, for a diagnostic line, `addr`. They read no aircraft table.
//!
//! # Layout of the crate
//!
//! One module per BDS register, as in C, plus the inference that chooses
//! among them:
//!
//! - `infer`: [`decode_comm_b`] and [`candidate_scores`], with the decoder
//!   table in C's order (empty response, BDS 1,0, 2,0, 3,0, 1,7, 4,0, 5,0,
//!   6,0, 4,4);
//! - `empty`, `bds10`, `bds17`, `bds20`, `bds30`, `bds40`, `bds44`, `bds50`,
//!   `bds60`: one decoder each, `fn(&mut ModesMessage, Store) -> i32`
//!   returning the score (0 rejects), writing the message only for
//!   `Store::Yes`;
//! - `field` and `convert`: the bit-field and numeric-conversion helpers the
//!   decoders share; `store`: the two-valued `Store` flag.

mod bds10;
mod bds17;
mod bds20;
mod bds30;
mod bds40;
mod bds44;
mod bds50;
mod bds60;
mod convert;
mod empty;
mod field;
mod infer;
mod store;

pub use infer::{candidate_scores, decode_comm_b};
