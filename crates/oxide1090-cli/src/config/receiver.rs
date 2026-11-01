// Copyright (C) 2026 Fred Clausen
// SPDX-License-Identifier: GPL-3.0-or-later
//
// Derived from readsb's `readsb.c` (`configSetDefaults`) and `readsb.h`
// (`struct _Modes`) at the parity commit 6a8287d7ad275fd3663918c74e6a7c2765b06a7e.
// The notices of the original follow.
//
// Part of readsb, a Mode-S/ADSB/TIS message decoder.
//
// readsb.c: main program & miscellany
//
// Copyright (c) 2019 Michael Wolf <michael@mictronics.de>
//
// This code is based on a detached fork of dump1090-fa.
//
// Copyright (c) 2014-2016 Oliver Jowett <oliver@mutability.co.uk>
//
// This file is free software: you can redistribute it and/or modify
// it under the terms of the GNU General Public License as published by
// the Free Software Foundation, either version 3 of the License, or
// any later version.
//
// This file is distributed in the hope that it will be useful, but
// WITHOUT ANY WARRANTY; without even the implied warranty of
// MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the GNU
// General Public License for more details.
//
// You should have received a copy of the GNU General Public License
// along with this program.  If not, see <http://www.gnu.org/licenses/>.
//
// This file incorporates work covered by the following copyright and
// license:
//
// Copyright (C) 2012 by Salvatore Sanfilippo <antirez@gmail.com>
//
// All rights reserved.
//
// Redistribution and use in source and binary forms, with or without
// modification, are permitted provided that the following conditions are
// met:
//
//  *  Redistributions of source code must retain the above copyright
//     notice, this list of conditions and the following disclaimer.
//
//  *  Redistributions in binary form must reproduce the above copyright
//     notice, this list of conditions and the following disclaimer in the
//     documentation and/or other materials provided with the distribution.
//
// THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS
// "AS IS" AND ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT
// LIMITED TO, THE IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS FOR
// A PARTICULAR PURPOSE ARE DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT
// HOLDER OR CONTRIBUTORS BE LIABLE FOR ANY DIRECT, INDIRECT, INCIDENTAL,
// SPECIAL, EXEMPLARY, OR CONSEQUENTIAL DAMAGES (INCLUDING, BUT NOT
// LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR SERVICES; LOSS OF USE,
// DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER CAUSED AND ON ANY
// THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY, OR TORT
// (INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE
// OF THIS SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.

//! The receiver location and tracking section of [`Config`](super::Config).
//!
//! The receiver's location, its range limit, and position persistence and
//! track expiry.

/// Receiver location and tracking settings. Field names are readsb's C field names in snake case.
#[derive(Debug, Clone, PartialEq)]
pub struct ReceiverConfig {
    /// Consecutive implausible CPR positions tolerated before a known position is invalidated.
    pub position_persistence: i32,
    /// How long JAERO positions stay valid, in milliseconds.
    pub track_expire_jaero: i64,
    /// Longest track expiry, in milliseconds; derived after parsing.
    pub track_expire_max: i64,
    /// Receiver latitude in degrees.
    pub f_user_lat: f64,
    /// Receiver longitude in degrees.
    pub f_user_lon: f64,
    /// Receiver altitude above mean sea level, in metres; -2e6 means unset.
    pub f_user_alt: f64,
    /// Maximum decoding range, in metres (450 nautical miles).
    pub max_range: f64,
    /// The `--lat` argument as given.
    pub lat_string: Option<Vec<u8>>,
    /// The `--lon` argument as given.
    pub lon_string: Option<Vec<u8>>,
    /// The receiver location is valid; derived after parsing.
    pub user_location_valid: bool,
    /// The receiver location may be used as a reference; derived after parsing.
    pub user_location_ref: bool,
}

impl ReceiverConfig {
    /// The value `configSetDefaults` leaves in every field of this section.
    pub(super) fn defaults() -> Self {
        Self {
            position_persistence: 4,
            track_expire_jaero: 1_980_000,
            track_expire_max: 0,
            f_user_lat: 0.0,
            f_user_lon: 0.0,
            f_user_alt: -2_000_000.0,
            max_range: 833_400.0,
            lat_string: Some(b"".to_vec()),
            lon_string: Some(b"".to_vec()),
            user_location_valid: false,
            user_location_ref: false,
        }
    }
}
