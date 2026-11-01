// Copyright (C) 2026 Fred Clausen
// SPDX-License-Identifier: GPL-3.0-or-later

//! Mode S frame-level decode and scoring: the port of the front half of
//! readsb's `mode_s.c`.
//!
//! [`Decoder::decode`] is `decodeModesMessage`: given a [`ModesMessage`] whose
//! `msg`, `msgbits`, `remote`, and `timestamp` the caller set, it checks the
//! CRC as each downlink format requires (repairing what it may), vets the
//! sender's address against the ICAO filter, and decodes the frame's fields.
//! [`Decoder::score`] is `scoreModesMessage`.
//!
//! Decode is a pure function of the frame, its metadata, a small
//! [`DecodeConfig`], the CRC tables, and the ICAO filter, which the
//! [`Decoder`] owns. It reads no aircraft table, receiver state, or clock, so
//! the same sequence of frames and filter operations always gives the same
//! messages. The filter is state: an address a frame adds changes how later
//! frames are judged, so a test input is an ordered sequence, not a set.
//!
//! This crate does no I/O and logs nothing. The Comm-B decode of DF20 and
//! DF21 is `oxide1090-commb`'s.
//!
//! # Layout of the crate
//!
//! - `config`: [`DecodeConfig`] and the enums of its settings;
//! - `stats`: [`DecodeStats`];
//! - `decoder`: [`Decoder`], the CRC stage per downlink format, and the
//!   source policy;
//! - `score`: `scoreModesMessage`;
//! - `df`: the downlink-format helpers and the per-format field decoding;
//! - `fields`: the identity and altitude field decoders.
//!
//! # Not yet ported
//!
//! The extended squitter sub-decoders and `decodeModeAMessage` arrive in
//! Task 03.9. Until then a DF17 or DF18 that gets past the CRC stage has only
//! its raw fields and `metype` set.

mod config;
mod decoder;
mod df;
mod fields;
#[cfg(test)]
mod frames;
mod score;
mod stats;

pub use config::{DecodeAll, DecodeConfig, FixDf, GarbagePorts, NetIngest, NetVerbatim};
pub use decoder::Decoder;
pub use stats::DecodeStats;
