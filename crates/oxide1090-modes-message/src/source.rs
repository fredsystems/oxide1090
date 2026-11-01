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

//! Where a message, and the address it announces, came from.

use crate::c_enum::c_enum;

c_enum! {
    /// Where did a bit of data arrive from (`datasource_t`, readsb.h:163-178)?
    ///
    /// In order of increasing priority: C compares sources with `<`, so the
    /// derived ordering is part of the contract and follows the C values.
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Default)]
    pub enum DataSource {
        /// `SOURCE_INVALID`: data is not valid.
        #[default]
        Invalid = 0,
        /// `SOURCE_INDIRECT`: data is of unknown quality.
        Indirect = 1,
        /// `SOURCE_MODE_AC`: A/C message.
        ModeAc = 2,
        /// `SOURCE_SBS`: data is of unknown quality.
        Sbs = 3,
        /// `SOURCE_MLAT`: derived from mlat.
        Mlat = 4,
        /// `SOURCE_MODE_S`: data from a Mode S message, no full CRC.
        ModeS = 5,
        /// `SOURCE_JAERO`: data is from satellite ADS-C.
        Jaero = 6,
        /// `SOURCE_MODE_S_CHECKED`: data from a Mode S message with full CRC.
        ModeSChecked = 7,
        /// `SOURCE_TISB`: data from a TIS-B extended squitter message.
        Tisb = 8,
        /// `SOURCE_ADSR`: data from an ADS-R extended squitter message.
        Adsr = 9,
        /// `SOURCE_NT`: data from an ADS-B non transponder extended squitter message.
        Nt = 10,
        /// `SOURCE_ADSB`: data from an ADS-B extended squitter message.
        Adsb = 11,
        /// `SOURCE_PRIO`: priority input.
        Prio = 12,
    }
}

c_enum! {
    /// What sort of address is this and who sent it (`addrtype_t`, readsb.h:183-203)?
    ///
    /// Earlier values are higher priority, and C compares them with `>=` (the
    /// garbage override, `mode_s.c`), so the derived ordering follows the C
    /// values. The C zero value is [`AddrType::AdsbIcao`], which is what a
    /// zeroed message holds before decode assigns [`AddrType::Unknown`].
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Default)]
    pub enum AddrType {
        /// `ADDR_ADSB_ICAO`: ADS-B, ICAO address, transponder sourced.
        #[default]
        AdsbIcao = 0,
        /// `ADDR_ADSB_ICAO_NT`: ADS-B, ICAO address, non-transponder.
        AdsbIcaoNt = 1,
        /// `ADDR_ADSR_ICAO`: ADS-R, ICAO address.
        AdsrIcao = 2,
        /// `ADDR_TISB_ICAO`: TIS-B, ICAO address.
        TisbIcao = 3,
        /// `ADDR_JAERO`.
        Jaero = 4,
        /// `ADDR_MLAT`.
        Mlat = 5,
        /// `ADDR_OTHER`.
        Other = 6,
        /// `ADDR_MODE_S`.
        ModeS = 7,
        /// `ADDR_ADSB_OTHER`: ADS-B, other address format.
        AdsbOther = 8,
        /// `ADDR_ADSR_OTHER`: ADS-R, other address format.
        AdsrOther = 9,
        /// `ADDR_TISB_TRACKFILE`: TIS-B, Mode A code plus track file number.
        TisbTrackfile = 10,
        /// `ADDR_TISB_OTHER`: TIS-B, other address format.
        TisbOther = 11,
        /// `ADDR_MODE_A`: Mode A.
        ModeA = 12,
        /// `ADDR_UNKNOWN`: unknown address format.
        Unknown = 13,
    }
}
