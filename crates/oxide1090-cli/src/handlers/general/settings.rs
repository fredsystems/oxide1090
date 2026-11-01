// Copyright (C) 2026 Fred Clausen
// SPDX-License-Identifier: GPL-3.0-or-later
//
// Derived from readsb's `readsb.c` (`parse_opt`) at the parity commit
// 6a8287d7ad275fd3663918c74e6a7c2765b06a7e. The notices of the original follow.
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

//! The General options that set a receiver, decoder, or input value: the location, ranges and
//! intervals, the preamble threshold, the frequency and gain, and the tracking limits.
//!
//! Every value is parsed as C does: `atof` or `atoi` (prefix parsers that never fail, so `abc` is
//! 0), `strtoll` for `--preamble-threshold` and `--freq`, then the C cast or narrowing on the
//! store. The float-to-integer casts are undefined in C for NaN and out-of-range input; they come
//! from `oxide1090-cparse` and give the reference build's result (see the module documentation of
//! the parent `handlers` module).

use oxide1090_cparse::{atof, atoi, c_double_to_i64_trunc, strtoll};

use crate::config::Config;
use crate::console::Console;
use crate::handlers::c_conversions::{low_i32, low_u32, nearbyint};
use crate::handlers::{HOURS, MINUTES, SECONDS};
use crate::key::OptionKey;

/// `PREAMBLE_THRESHOLD_MIN` and `_MAX` (`demod_2400.h:28`, `34`).
const PREAMBLE_THRESHOLD_MIN: i64 = 40;
const PREAMBLE_THRESHOLD_MAX: i64 = 400;

/// What C converts `--range-outline-hours` below to: one minute, in milliseconds.
const RANGE_OUTLINE_MINIMUM: i64 = 60_000;

/// Applies `key` if it is a General setting; `false` when it is not.
pub(super) fn parse(
    key: OptionKey,
    arg: &[u8],
    config: &mut Config,
    console: &mut dyn Console,
) -> bool {
    receiver(key, arg, config) || decoding(key, arg, config) || intervals(key, arg, config, console)
}

/// `--lat`, `--lon`, `--max-range`, `--jaero-timeout`, `--position-persistence`
/// (`readsb.c:1803-1815`, `1903-1908`).
///
/// The location keeps both the text (`latString`) and the number; a later option replaces both.
fn receiver(key: OptionKey, arg: &[u8], config: &mut Config) -> bool {
    match key {
        OptionKey::Lat => {
            config.receiver.lat_string = Some(arg.to_vec());
            config.receiver.f_user_lat = atof(arg);
        }
        OptionKey::Lon => {
            config.receiver.lon_string = Some(arg.to_vec());
            config.receiver.f_user_lon = atof(arg);
        }
        OptionKey::MaxRange => config.receiver.max_range = atof(arg) * 1852.0,
        OptionKey::JaeroTimeout => {
            config.receiver.track_expire_jaero = c_double_to_i64_trunc(atof(arg) * MINUTES);
        }
        OptionKey::PositionPersistence => {
            config.receiver.position_persistence = atoi(arg).max(0);
        }
        _ => return false,
    }
    true
}

/// `--preamble-threshold`, `--freq`, `--gain` (`readsb.c:1702-1708`, `1727-1729`).
///
/// `--gain` only stores the text; `configAfterParse` parses it.
fn decoding(key: OptionKey, arg: &[u8], config: &mut Config) -> bool {
    match key {
        OptionKey::PreambleThreshold => {
            let clamped = strtoll(arg, 10)
                .value
                .clamp(PREAMBLE_THRESHOLD_MIN, PREAMBLE_THRESHOLD_MAX);
            config.decode.preamble_threshold = low_u32(clamped);
        }
        OptionKey::Freq => config.device.freq = low_i32(strtoll(arg, 10).value),
        OptionKey::Gain => config.device.gain_arg = Some(arg.to_vec()),
        _ => return false,
    }
    true
}

/// `--interactive-ttl`, `--auto-exit`, `--stats-every`, `--range-outline-hours`
/// (`readsb.c:1800-1802`, `1823-1838`).
fn intervals(key: OptionKey, arg: &[u8], config: &mut Config, console: &mut dyn Console) -> bool {
    match key {
        OptionKey::InteractiveTTL => {
            config.decode.interactive_display_ttl = c_double_to_i64_trunc(SECONDS * atof(arg));
        }
        OptionKey::AutoExit => {
            config.decode.auto_exit = c_double_to_i64_trunc(atof(arg) * SECONDS);
        }
        OptionKey::StatsEvery => config.decode.stats_display_interval = stats_every(arg),
        OptionKey::RangeOutlineDuration => range_outline_duration(arg, config, console),
        _ => return false,
    }
    true
}

/// `((int64_t) nearbyint(atof(arg) / 10.0)) * 10 * SECONDS`, with 0 replaced by ten seconds.
///
/// The multiplication is signed `int64_t` arithmetic: for a count beyond about 9.2e14 C overflows,
/// which is undefined; both supported targets wrap, so this wraps.
fn stats_every(arg: &[u8]) -> i64 {
    let tens = c_double_to_i64_trunc(nearbyint(atof(arg) / 10.0));
    match tens.wrapping_mul(10).wrapping_mul(1_000) {
        0 => 10_000,
        interval => interval,
    }
}

/// `(int64_t) (atof(arg) * HOURS)`, raised to one minute with a message when smaller.
fn range_outline_duration(arg: &[u8], config: &mut Config, console: &mut dyn Console) {
    let duration = c_double_to_i64_trunc(atof(arg) * HOURS);
    if duration < RANGE_OUTLINE_MINIMUM {
        config.json.range_outline_duration = RANGE_OUTLINE_MINIMUM;
        console.err(b"--range-outline-hours too small, using minimum value 0.016\n");
    } else {
        config.json.range_outline_duration = duration;
    }
}
