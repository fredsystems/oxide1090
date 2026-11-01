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

//! The return value of `decodeModesMessage`.

use crate::c_enum::c_enum;

c_enum! {
    /// What `decodeModesMessage` returns and stores in `decodeResult`
    /// (`mode_s.c:430-432`, the `decode_return` uses and the comment above them).
    ///
    /// These are the only three values C ever assigns, so unlike the C `int`
    /// the field is closed over them.
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
    pub enum DecodeResult {
        /// `0`: all OK.
        #[default]
        Accepted = 0,
        /// `-1`: the message might be valid, but the CRC could not be
        /// validated against a known ICAO address ("reject unknown hex").
        UnknownAddress = -1,
        /// `-2`: bad message or unrepairable CRC error ("reject bad").
        Bad = -2,
    }
}
