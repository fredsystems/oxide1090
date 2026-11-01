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

//! How a heading field is to be interpreted.

use crate::c_enum::c_enum;

c_enum! {
    /// How to interpret a heading (`heading_type_t`, readsb.h:244-252).
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
    pub enum HeadingType {
        /// `HEADING_INVALID`: not set.
        #[default]
        Invalid = 0,
        /// `HEADING_GROUND_TRACK`: direction of track over ground, degrees clockwise from true north.
        GroundTrack = 1,
        /// `HEADING_TRUE`: heading, degrees clockwise from true north.
        True = 2,
        /// `HEADING_MAGNETIC`: heading, degrees clockwise from magnetic north.
        Magnetic = 3,
        /// `HEADING_MAGNETIC_OR_TRUE`: magnetic or true depending on the HRD bit in `opstatus`.
        MagneticOrTrue = 4,
        /// `HEADING_TRACK_OR_HEADING`: ground track / magnetic / true depending on the TAH bit in `opstatus`.
        TrackOrHeading = 5,
    }
}
