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
//! This crate does no I/O. Its one diagnostic is the rejected-callsign line
//! of the identification decoder, on the `Callsign` debug category of
//! `oxide1090-log`. The Comm-B decode of DF20 and DF21 is `oxide1090-commb`'s.
//!
//! The extended squitter decoders (`es`) are the port of the rest of
//! `mode_s.c`: DF17 and DF18's ME field, by type code. [`decode_mode_a_message`]
//! is `decodeModeAMessage` of `mode_ac.c`, for the 2-byte Mode A/C frames the
//! input path hands over.
//!
//! # Layout of the crate
//!
//! - `config`: [`DecodeConfig`] and the enums of its settings;
//! - `stats`: [`DecodeStats`];
//! - `decoder`: [`Decoder`], the CRC stage per downlink format, and the
//!   source policy;
//! - `score`: `scoreModesMessage`;
//! - `df`: the downlink-format helpers and the per-format field decoding;
//! - `es`: the extended squitter decoders, one module per message family;
//! - `fields`: the identity and altitude field decoders;
//! - `mode_a`: [`decode_mode_a_message`].

mod config;
mod decoder;
mod df;
mod es;
mod fields;
#[cfg(test)]
mod frames;
mod mode_a;
mod score;
mod stats;

pub use config::{DecodeAll, DecodeConfig, FixDf, GarbagePorts, NetIngest, NetVerbatim};
pub use decoder::Decoder;
pub use mode_a::decode_mode_a_message;
pub use stats::DecodeStats;
