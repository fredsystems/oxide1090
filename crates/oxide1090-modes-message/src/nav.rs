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

//! Navigation targets: Target State & Status and Comm-B BDS 4,0 vertical intent
//! (the `nav` member of the message).

use crate::c_enum::c_enum;
use crate::heading::HeadingType;

c_enum! {
    /// Where the selected altitude came from (`nav_altitude_source_t`, readsb.h:292-298).
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
    pub enum NavAltitudeSource {
        /// `NAV_ALT_INVALID`: not set.
        #[default]
        Invalid = 0,
        /// `NAV_ALT_UNKNOWN`.
        Unknown = 1,
        /// `NAV_ALT_AIRCRAFT`.
        Aircraft = 2,
        /// `NAV_ALT_MCP`.
        Mcp = 3,
        /// `NAV_ALT_FMS`.
        Fms = 4,
    }
}

/// The enabled autopilot modes: a bitmask of the `nav_modes_t` flags
/// (readsb.h:268-276).
///
/// C declares `nav_modes_t` as an enum but ORs its enumerators together, so
/// this is a flag set, not an enum. The widest flag is `0x20`, so a `u8`
/// holds every combination.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct NavModes(pub u8);

impl NavModes {
    /// `NAV_MODE_AUTOPILOT`.
    pub const AUTOPILOT: Self = Self(1);
    /// `NAV_MODE_VNAV`.
    pub const VNAV: Self = Self(2);
    /// `NAV_MODE_ALT_HOLD`.
    pub const ALT_HOLD: Self = Self(4);
    /// `NAV_MODE_APPROACH`.
    pub const APPROACH: Self = Self(8);
    /// `NAV_MODE_LNAV`.
    pub const LNAV: Self = Self(16);
    /// `NAV_MODE_TCAS`.
    pub const TCAS: Self = Self(32);

    /// The raw bitmask, as C stores it.
    #[must_use]
    pub const fn bits(self) -> u8 {
        self.0
    }

    /// Whether every flag in `other` is set in `self`.
    #[must_use]
    pub const fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }

    /// Sets every flag in `other` (C: `mm->nav.modes |= flag`).
    pub const fn insert(&mut self, other: Self) {
        self.0 |= other.0;
    }
}

/// Target State & Status (ADS-B V2 only) combined with Comm-B BDS 4,0
/// vertical intent (the anonymous `nav` struct of `struct modesMessage`,
/// readsb.h:1241-1257).
///
/// Shared between the extended squitter and Comm-B decoders. The `bool`s
/// mirror C `bool` members of the decoded wire message; see the crate
/// documentation for why they are not enums.
#[expect(
    clippy::struct_excessive_bools,
    reason = "the bools mirror C bool members of the decoded wire message (layout boundary, oxide1090-state-representation); each is dumped as 0/1 by the C harness"
)]
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Nav {
    /// FMS selected altitude.
    pub fms_altitude: u32,
    /// MCP/FCU selected altitude.
    pub mcp_altitude: u32,
    /// Altimeter setting (QFE or QNH/QNE), millibars.
    pub qnh: f32,
    /// Heading, degrees (0-359); could be magnetic or true heading, magnetic recommended.
    pub heading: f32,
    /// `heading` is valid.
    pub heading_valid: bool,
    /// `fms_altitude` is valid.
    pub fms_altitude_valid: bool,
    /// `mcp_altitude` is valid.
    pub mcp_altitude_valid: bool,
    /// `qnh` is valid.
    pub qnh_valid: bool,
    /// `modes` is valid.
    pub modes_valid: bool,
    /// How to interpret `heading`.
    pub heading_type: HeadingType,

    /// Where the selected altitude came from.
    pub altitude_source: NavAltitudeSource,

    /// The enabled autopilot modes.
    pub modes: NavModes,
}
