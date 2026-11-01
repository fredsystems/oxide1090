// Copyright (C) 2026 Fred Clausen
// SPDX-License-Identifier: GPL-3.0-or-later
//
// Derived from readsb's `readsb.c` at the parity commit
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

//! `parseGainOpt` (`readsb.c:1636-1692`): turns the `--gain` argument into the device's gain settings.
//!
//! `--gain` only stores its text; `configAfterParse` calls `parse_gain_opt` once the whole command
//! line has been read. The grammar has two forms:
//!
//! - `auto[-verbose][,min-gain[,noise-low[,noise-high[,loud]]]]`, matched case-insensitively on its
//!   prefix (`autoXYZ` counts). It needs an RTL-SDR, which the default build does not have: for any
//!   other device type it prints `autogain not supported for non rtl-sdr devices` and changes
//!   nothing but `gain_startup`. The RTL-SDR half is kept so the function is `parseGainOpt` and not
//!   a part of it, but no option of the default build can select that device type, so it is never
//!   reached from `parse_command_line`.
//! - Anything else is a gain in dB, read as `atof` does and stored in tenths of a dB.

use oxide1090_cparse::{atof, atoi, c_double_to_i32_trunc};

use crate::config::{DeviceConfig, SdrType};
use crate::console::Console;

/// `Modes.gainStartup` after any `--gain`.
const GAIN_STARTUP: i8 = 8;

/// The gain `auto` starts from, in tenths of a dB.
const AUTO_START_GAIN: i32 = 300;

/// `auto`'s lower noise threshold when its token is absent.
const DEFAULT_NOISE_LOW: u32 = 34;

/// `auto`'s upper noise threshold when its token is absent.
const DEFAULT_NOISE_HIGH: u32 = 36;

/// `auto`'s loud threshold when its token is absent.
const DEFAULT_LOUD: u32 = 243;

/// `parseGainOpt(arg)`: applies the `--gain` text `arg` to `device`, writing C's messages to `console`.
pub(crate) fn parse_gain_opt(arg: &[u8], device: &mut DeviceConfig, console: &mut dyn Console) {
    device.gain_startup = GAIN_STARTUP;
    if has_prefix_ignore_case(arg, b"auto") {
        parse_auto(arg, device, console);
    } else {
        device.gain = c_double_to_i32_trunc(atof(arg) * 10.0);
        device.auto_gain = false;
        device.gain_quiet = false;
        device.min_gain = 0;
    }
}

/// `strcasestr(arg, prefix) == arg`: `arg` starts with `prefix`, ignoring ASCII case.
fn has_prefix_ignore_case(arg: &[u8], prefix: &[u8]) -> bool {
    arg.get(..prefix.len())
        .is_some_and(|head| head.eq_ignore_ascii_case(prefix))
}

/// The `auto` form (`readsb.c:1644-1685`).
fn parse_auto(arg: &[u8], device: &mut DeviceConfig, console: &mut dyn Console) {
    if device.sdr_type != SdrType::RtlSdr {
        console.err(b"autogain not supported for non rtl-sdr devices\n");
        return;
    }
    if has_prefix_ignore_case(arg, b"auto-verbose") {
        console.err(b"autogain enabled, verbose mode\n");
        device.gain_quiet = false;
    } else {
        console.err(b"autogain enabled, silent mode, suppressing gain changing messages\n");
        device.gain_quiet = true;
    }
    device.auto_gain = true;
    device.gain = AUTO_START_GAIN;

    let mut tokens = arg.split(|&byte| byte == b',').skip(1);
    device.min_gain = tokens
        .next()
        .map_or(0, |token| c_double_to_i32_trunc(atof(token) * 10.0));
    device.gain = device.gain.max(device.min_gain);
    device.noise_low_threshold = threshold(tokens.next(), DEFAULT_NOISE_LOW);
    device.noise_high_threshold = threshold(tokens.next(), DEFAULT_NOISE_HIGH);
    device.loud_threshold = threshold(tokens.next(), DEFAULT_LOUD);

    let summary = format!(
        "lowestGain: {:4.1} noiseLowThreshold: {:3} noiseHighThreshold: {:3} loudThreshold: {:3}\n",
        f64::from(device.min_gain) / 10.0,
        printed_int(device.noise_low_threshold),
        printed_int(device.noise_high_threshold),
        printed_int(device.loud_threshold),
    );
    console.err(summary.as_bytes());
}

/// A threshold token: `atoi` stored in a `uint32_t`, or `default` when the token is absent. A present
/// but empty token is 0, not the default.
fn threshold(token: Option<&[u8]>, default: u32) -> u32 {
    token.map_or(default, |token| {
        u32::from_le_bytes(atoi(token).to_le_bytes())
    })
}

/// What C's `%d` shows for a `uint32_t` argument: the same 32 bits read as signed.
const fn printed_int(value: u32) -> i32 {
    i32::from_le_bytes(value.to_le_bytes())
}
