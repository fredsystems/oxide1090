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

//! The inferred format of a Comm-B message.

use crate::c_enum::c_enum;

c_enum! {
    /// The inferred format of a Comm-B message (`commb_format_t`, readsb.h:254-266).
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
    pub enum CommBFormat {
        /// `COMMB_UNKNOWN`.
        #[default]
        Unknown = 0,
        /// `COMMB_AMBIGUOUS`.
        Ambiguous = 1,
        /// `COMMB_EMPTY_RESPONSE`.
        EmptyResponse = 2,
        /// `COMMB_DATALINK_CAPS`.
        DatalinkCaps = 3,
        /// `COMMB_GICB_CAPS`.
        GicbCaps = 4,
        /// `COMMB_AIRCRAFT_IDENT`.
        AircraftIdent = 5,
        /// `COMMB_ACAS_RA`.
        AcasRa = 6,
        /// `COMMB_VERTICAL_INTENT`.
        VerticalIntent = 7,
        /// `COMMB_TRACK_TURN`.
        TrackTurn = 8,
        /// `COMMB_HEADING_SPEED`.
        HeadingSpeed = 9,
        /// `COMMB_METEOROLOGICAL_ROUTINE`.
        MeteorologicalRoutine = 10,
    }
}
