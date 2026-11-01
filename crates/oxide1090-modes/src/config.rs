// Copyright (C) 2026 Fred Clausen
// SPDX-License-Identifier: GPL-3.0-or-later

//! The decode configuration: the handful of `Modes.*` settings that
//! `decodeModesMessage` reads.

/// Whether a one-bit error in the downlink-format field of a would-be DF17
/// is repaired (`Modes.fixDF`, off with `--no-fix-df`).
///
/// Repair also needs error correction to be on (`ErrorCorrection` other than
/// `Off`), as `Modes.nfix_crc` does in C.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum FixDf {
    /// `fixDF` is non-zero (readsb's default).
    #[default]
    Enabled,
    /// `fixDF` is zero.
    Disabled,
}

/// Whether decode carries on after a rejection (`Modes.decode_all`).
///
/// With [`DecodeAll::Disabled`] decode returns at the first rejection, leaving
/// the rest of the message unset. With [`DecodeAll::Enabled`] it still decodes
/// every field it can, and returns the last rejection's result.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum DecodeAll {
    /// `decode_all` is zero (readsb's default).
    #[default]
    Disabled,
    /// `decode_all` is non-zero.
    Enabled,
}

/// Whether decode keeps the uncorrected frame in `verbatim`
/// (`Modes.net_verbatim`, `--net-verbatim`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum NetVerbatim {
    /// `net_verbatim` is zero (readsb's default).
    #[default]
    Disabled,
    /// `net_verbatim` is non-zero.
    Enabled,
}

/// Whether this instance is a network ingest node (`Modes.netIngest`,
/// `--net-ingest`), which treats untimestamped remote messages as garbage.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum NetIngest {
    /// `netIngest` is zero (readsb's default).
    #[default]
    Disabled,
    /// `netIngest` is non-zero.
    Enabled,
}

/// Whether garbage ports are in use (`Modes.garbage_ports`, `--net-garbage`).
///
/// C holds the port list as a string, and decode only asks whether it is
/// non-NULL.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum GarbagePorts {
    /// `garbage_ports` is non-NULL.
    Configured,
    /// `garbage_ports` is NULL (readsb's default).
    #[default]
    Unset,
}

/// The settings decode reads, with readsb's `configSetDefaults` values as the
/// default.
///
/// `Modes.nfix_crc` is the sixth setting decode reads. It is not repeated
/// here: it is the [`ErrorCorrection`](oxide1090_crc::ErrorCorrection) the
/// [`Decoder`](crate::Decoder) is built with, which also sizes its CRC tables.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct DecodeConfig {
    /// `Modes.fixDF`.
    pub fix_df: FixDf,
    /// `Modes.decode_all`.
    pub decode_all: DecodeAll,
    /// `Modes.net_verbatim`.
    pub net_verbatim: NetVerbatim,
    /// `Modes.netIngest`.
    pub net_ingest: NetIngest,
    /// `Modes.garbage_ports`.
    pub garbage_ports: GarbagePorts,
}
