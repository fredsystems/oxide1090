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

//! The kind of Compact Position Reporting encoding a message carries.

use crate::c_enum::c_enum;

c_enum! {
    /// The CPR encoding used (`cpr_type_t`, readsb.h:234-237).
    ///
    /// `Coarse` is declared by C but never produced by decode.
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
    pub enum CprType {
        /// `CPR_INVALID`.
        #[default]
        Invalid = 0,
        /// `CPR_SURFACE`.
        Surface = 1,
        /// `CPR_AIRBORNE`.
        Airborne = 2,
        /// `CPR_COARSE`: coarse TIS-B.
        Coarse = 3,
    }
}
