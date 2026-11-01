// Copyright (C) 2026 Fred Clausen
// SPDX-License-Identifier: GPL-3.0-or-later

//! Test support for the decode differential suite (`tests/c_decode.rs`).
//!
//! The suite compares `oxide1090-modes` against the C reference's
//! `decode_dump` harness (`harness/README.md`). Each comparison is an ordered
//! program of `decode_dump` directives and frames, because decode owns the
//! ICAO filter and so its answers depend on what came before.
//!
//! - `interp`: the directive language, run in process against `Decoder`;
//! - `c_dump`: one block rendered in `decode_dump`'s exact format;
//! - `generator`: the deterministic generator of random sequences;
//! - `sweeps`: scripted sweeps that walk one field through its whole range;
//! - `beast`: a test-only Beast frame extractor;
//! - `sdre`: input literals taken from `sdre-rust-adsb-parser`;
//! - `corpus`: sequences built from those literals and from the maintainer's
//!   capture, if one is supplied;
//! - `runner`: runs a sequence through `decode_dump` and the interpreter in
//!   lock step and compares the output byte for byte;
//! - `coverage`: counts what the C output reached, so a generator that stops
//!   reaching a path fails the suite.

pub(crate) mod beast;
pub(crate) mod c_dump;
pub(crate) mod corpus;
pub(crate) mod coverage;
pub(crate) mod generator;
pub(crate) mod interp;
pub(crate) mod runner;
pub(crate) mod sdre;
pub(crate) mod sweeps;
