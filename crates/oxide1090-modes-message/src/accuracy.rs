// Copyright (C) 2026 Fred Clausen
// SPDX-License-Identifier: GPL-3.0-or-later
//
// Derived from readsb.h, which carries:
//
// Part of readsb, a Mode-S/ADSB/TIS message decoder.
//
// readsb.h: main program header
//
// Copyright (c) 2019 Michael Wolf <michael@mictronics.de>
//
// This code is based on a detached fork of dump1090-fa.
//
// Copyright (c) 2014-2016 Oliver Jowett <oliver@mutability.co.uk>
//
// This file incorporates work covered by the following copyright and
// license:
//
// Copyright (C) 2012 by Salvatore Sanfilippo <antirez@gmail.com>
//
// All rights reserved. (BSD-style terms, as in readsb.h.)

//! Integrity and accuracy indicators (the `accuracy` member of the message).

use crate::c_enum::c_enum;

c_enum! {
    /// How the SIL probability is to be interpreted (`sil_type_t`, readsb.h:229-232).
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
    pub enum SilType {
        /// `SIL_INVALID`: not set.
        #[default]
        Invalid = 0,
        /// `SIL_UNKNOWN`.
        Unknown = 1,
        /// `SIL_PER_SAMPLE`.
        PerSample = 2,
        /// `SIL_PER_HOUR`.
        PerHour = 3,
    }
}

/// Various integrity/accuracy things (the anonymous `accuracy` struct of
/// `struct modesMessage`, readsb.h:1175-1200).
///
/// The `bool`s mirror C `bool` members of the decoded wire message; see the
/// crate documentation for why they are not enums.
#[expect(
    clippy::struct_excessive_bools,
    reason = "the bools mirror C bool members of the decoded wire message (layout boundary, oxide1090-state-representation); each is dumped as 0/1 by the C harness"
)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Accuracy {
    /// `nic_a` is valid.
    pub nic_a_valid: bool,
    /// `nic_b` is valid.
    pub nic_b_valid: bool,
    /// `nic_c` is valid.
    pub nic_c_valid: bool,
    /// `nic_baro` is valid.
    pub nic_baro_valid: bool,
    /// `nac_p` is valid.
    pub nac_p_valid: bool,
    /// `nac_v` is valid.
    pub nac_v_valid: bool,
    /// `gva` is valid.
    pub gva_valid: bool,
    /// `sda` is valid.
    pub sda_valid: bool,

    /// NIC supplement A, if `nic_a_valid`.
    pub nic_a: bool,
    /// NIC supplement B, if `nic_b_valid`.
    pub nic_b: bool,
    /// NIC supplement C, if `nic_c_valid`.
    pub nic_c: bool,
    /// Barometric altitude integrity code, if `nic_baro_valid`.
    pub nic_baro: bool,

    /// Navigation accuracy category for position, if `nac_p_valid`.
    pub nac_p: u32,
    /// Navigation accuracy category for velocity, if `nac_v_valid`.
    pub nac_v: u32,

    /// Source integrity level, if `sil_type` is not [`SilType::Invalid`].
    pub sil: u32,

    /// Geometric vertical accuracy, if `gva_valid`.
    pub gva: u32,

    /// System design assurance, if `sda_valid`.
    pub sda: u32,
    /// How `sil` is to be interpreted.
    pub sil_type: SilType,
}
