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

//! Altitude units and the air/ground state.

use crate::c_enum::c_enum;

c_enum! {
    /// The unit an altitude is reported in (`altitude_unit_t`, readsb.h:209-213).
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
    pub enum AltitudeUnit {
        /// `UNIT_FEET`.
        #[default]
        Feet = 0,
        /// `UNIT_METERS`.
        Meters = 1,
    }
}

c_enum! {
    /// The air/ground state of the aircraft (`airground_t`, readsb.h:221-227).
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
    pub enum AirGround {
        /// `AG_INVALID`: not set.
        #[default]
        Invalid = 0,
        /// `AG_GROUND`.
        Ground = 1,
        /// `AG_AIRBORNE`.
        Airborne = 2,
        /// `AG_UNCERTAIN`.
        Uncertain = 3,
    }
}
