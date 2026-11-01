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

//! ADS-B operational status (the `opstatus` member of the message).

use crate::accuracy::SilType;
use crate::c_enum::c_enum;
use crate::heading::HeadingType;

c_enum! {
    /// Whether `opstatus` reports a track angle or a heading (the anonymous
    /// enum of `opstatus.track_angle`, readsb.h:1209-1212).
    ///
    /// C never assigns this member, so decode leaves it at `Heading`.
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
    pub enum TrackAngle {
        /// `ANGLE_HEADING`.
        #[default]
        Heading = 0,
        /// `ANGLE_TRACK`.
        Track = 1,
    }
}

/// Operational status (the anonymous `opstatus` struct of
/// `struct modesMessage`, readsb.h:1204-1235).
///
/// C declares the trailing members as `unsigned` bitfields. One-bit fields
/// are `bool`; the two wider ones (`version`, `cc_tc`) are `u8` holding the
/// field's width. The `bool`s mirror C bitfields of the decoded wire message;
/// see the crate documentation for why they are not enums.
#[expect(
    clippy::struct_excessive_bools,
    reason = "the bools mirror C one-bit bitfields of the decoded wire message (layout boundary, oxide1090-state-representation); each is dumped as 0/1 by the C harness"
)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct OpStatus {
    /// SIL type reported by the operational status.
    pub sil_type: SilType,
    /// What the TAH bit selects (see [`HeadingType::TrackOrHeading`]).
    pub tah: HeadingType,
    /// What the HRD bit selects (see [`HeadingType::MagneticOrTrue`]).
    pub hrd: HeadingType,
    /// Whether this is a track angle or a heading; never assigned by C.
    pub track_angle: TrackAngle,

    /// `cc_lw`, valid if `cc_lw_valid`.
    pub cc_lw: u32,
    /// `cc_antenna_offset`.
    pub cc_antenna_offset: u32,

    /// Bitfield `valid:1`.
    pub valid: bool,
    /// Bitfield `version:3`, 0-7.
    pub version: u8,

    /// Bitfield `om_acas_ra:1`.
    pub om_acas_ra: bool,
    /// Bitfield `om_ident:1`.
    pub om_ident: bool,
    /// Bitfield `om_atc:1`.
    pub om_atc: bool,
    /// Bitfield `om_saf:1`.
    pub om_saf: bool,

    /// Bitfield `cc_acas:1`.
    pub cc_acas: bool,
    /// Bitfield `cc_cdti:1`.
    pub cc_cdti: bool,
    /// Bitfield `cc_1090_in:1`.
    pub cc_1090_in: bool,
    /// Bitfield `cc_arv:1`.
    pub cc_arv: bool,
    /// Bitfield `cc_ts:1`.
    pub cc_ts: bool,
    /// Bitfield `cc_tc:2`, 0-3.
    pub cc_tc: u8,
    /// Bitfield `cc_uat_in:1`.
    pub cc_uat_in: bool,
    /// Bitfield `cc_poa:1`.
    pub cc_poa: bool,
    /// Bitfield `cc_b2_low:1`.
    pub cc_b2_low: bool,
    /// Bitfield `cc_lw_valid:1`: `cc_lw` is valid.
    pub cc_lw_valid: bool,
}
