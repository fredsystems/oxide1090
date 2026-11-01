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

//! Emergency/priority status.

use crate::c_enum::c_enum;

c_enum! {
    /// Emergency/priority status (`emergency_t`, readsb.h:280-290).
    ///
    /// Matches the encoding of the ES type 28/1 emergency/priority status
    /// subfield, which C assigns straight from a 3-bit field, so every 3-bit
    /// value has a variant.
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
    pub enum Emergency {
        /// `EMERGENCY_NONE`.
        #[default]
        None = 0,
        /// `EMERGENCY_GENERAL`.
        General = 1,
        /// `EMERGENCY_LIFEGUARD`.
        Lifeguard = 2,
        /// `EMERGENCY_MINFUEL`.
        MinFuel = 3,
        /// `EMERGENCY_NORDO`.
        Nordo = 4,
        /// `EMERGENCY_UNLAWFUL`.
        Unlawful = 5,
        /// `EMERGENCY_DOWNED`.
        Downed = 6,
        /// `EMERGENCY_RESERVED`.
        Reserved = 7,
    }
}
