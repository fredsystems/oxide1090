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

//! `--devel=<keyword>[,<value>]` (`readsb.c:2196-2355`): development switches.
//!
//! The argument is split on commas with `strsep`, so empty fields are kept. Only the first field (the
//! keyword) and the second (its value) matter; further fields are ignored. The keyword is compared
//! case-insensitively. An unknown keyword, or a keyword that needs a value when the argument has
//! no comma, is ignored without a message. The option can repeat; each occurrence applies its own
//! keyword.
//!
//! The 39 keywords are three kinds: 24 flags that ignore any value, 12 that need one, and 3 that
//! take one optionally (`lastStatus`, `apiThreads`, `log_ppm`).

use oxide1090_cparse::{atof, atoi, c_double_to_i64_trunc};

use crate::argp::HandlerResult;
use crate::config::Config;
use crate::console::Console;
use crate::handlers::SECONDS;
use crate::handlers::c_conversions::{float_from_double, low_i8, low_i32, reinterpret_u32};
use crate::handlers::tokenize::tokenize_commas;

/// A keyword that sets or clears flags and ignores any value.
type FlagKeyword = (&'static [u8], fn(&mut Config, &mut dyn Console));

/// A keyword that does something only when the argument has a value.
type ValueKeyword = (&'static [u8], fn(&mut Config, &mut dyn Console, &[u8]));

/// `ping_reject`'s partner `ping_reduce` is half of it.
const PING_REDUCE_DIVISOR: i32 = 2;

/// The flag keywords.
const FLAGS: &[FlagKeyword] = &[
    (b"legacy_history", |c, _| c.debug.legacy_history = true),
    (b"readProxy", |c, _| c.debug.read_proxy = true),
    (b"beast_forward_noforward", |c, _| {
        c.debug.beast_forward_noforward = true;
    }),
    (b"beast_set_noforward_timestamp", |c, _| {
        c.debug.beast_set_noforward_timestamp = true;
    }),
    (b"ifile_no_synthetic", |c, _| {
        c.debug.ifile_no_synthetic = true;
    }),
    (b"sbs_extra_fields", |c, _| c.debug.sbs_extra_fields = true),
    (b"json_age_fields", |c, _| c.debug.json_age_fields = true),
    (b"beast_dated_dirs", |c, _| c.debug.beast_dated_dirs = true),
    (b"accept_synthetic", |c, _| {
        c.debug.dump_accept_synthetic_now = true;
    }),
    (b"ignore_synthetic", |c, _| {
        c.debug.dump_ignore_synthetic_now = true;
    }),
    (b"dump_reduce", |c, console| {
        c.debug.dump_reduce = true;
        console.err(b"Modes.dump_reduce: 1\n");
    }),
    (b"incrementId", |c, _| c.debug.increment_id = true),
    (b"debugPlanefinder", |c, _| c.debug.debug_planefinder = true),
    (b"debugFlush", |c, _| c.debug.debug_flush = true),
    (b"omitGlobeFiles", |c, _| c.debug.omit_globe_files = true),
    (b"disableAcasCsv", |c, _| c.debug.enable_acas_csv = false),
    (b"disableAcasJson", |c, _| c.debug.enable_acas_json = false),
    (b"enableClientsJson", |c, _| {
        c.debug.enable_clients_json = true;
    }),
    (b"tar1090NoGlobe", |c, _| c.debug.tar1090_no_globe = true),
    (b"provokeSegfault", |c, _| {
        c.debug.debug_provoke_segfault = true;
    }),
    (b"debugGPS", |c, _| c.debug.debug_gps = true),
    (b"debugSerial", |c, _| c.debug.debug_serial = true),
    (b"debugZstd", |c, _| c.debug.debug_zstd = true),
    (b"disableZstd", |c, _| {
        c.debug.enable_zstd = false;
        c.json.enable_bin_gz = true;
    }),
];

/// The keywords that need a value: with no comma in the argument they do nothing.
const VALUED: &[ValueKeyword] = &[
    (b"ping_reject", |c, _, value| {
        c.debug.ping_reject = atoi(value);
        c.debug.ping_reduce = c.debug.ping_reject / PING_REDUCE_DIVISOR;
    }),
    (b"log_usb_jitter", |c, _, value| {
        c.debug.log_usb_jitter = atoi(value);
    }),
    (b"traceLast", |c, _, value| {
        c.debug.trace_last_max = atoi(value);
    }),
    (b"beforeLandHighRes", |c, _, value| {
        c.debug.before_land_high_res = atoi(value);
    }),
    (b"afterGroundTransitionHighRes", |c, _, value| {
        // `atoi(...) * SECONDS` is a `long long`; the `int` field keeps its low 32 bits.
        c.debug.after_ground_transition_high_res = low_i32(i64::from(atoi(value)) * 1_000);
    }),
    (b"ingestLimitRate", |c, _, value| {
        c.debug.ingest_limit_rate = atoi(value);
    }),
    (b"ingestLimitPositionRate", |c, _, value| {
        c.debug.ingest_limit_position_rate = atoi(value);
    }),
    (b"sbs_override_squawk", |c, _, value| {
        c.debug.sbs_override_squawk = atoi(value);
    }),
    (b"messageRateMult", |c, _, value| {
        c.debug.message_rate_mult = float_from_double(atof(value));
    }),
    (b"mlatForceInterval", |c, _, value| {
        c.debug.mlat_force_interval = c_double_to_i64_trunc(atof(value) * SECONDS);
    }),
    (b"mlatForceDistance", |c, _, value| {
        c.debug.mlat_force_distance = atof(value) * 1e3;
    }),
    (b"forwardMinMessages", |c, console, value| {
        c.debug.net_forward_min_messages = reinterpret_u32(atoi(value));
        let line = format!("forwardMinMessages: {}\n", c.debug.net_forward_min_messages);
        console.err(line.as_bytes());
    }),
];

/// Applies one `--devel` argument.
pub(super) fn parse_devel(
    arg: &[u8],
    config: &mut Config,
    console: &mut dyn Console,
) -> HandlerResult {
    let tokens = tokenize_commas(arg);
    let Some(keyword) = tokens.first() else {
        return HandlerResult::Continue;
    };
    let value = tokens.get(1).copied();

    if let Some((_, apply)) = FLAGS
        .iter()
        .find(|(name, _)| keyword.eq_ignore_ascii_case(name))
    {
        apply(config, console);
    }
    if let Some(value) = value
        && let Some((_, apply)) = VALUED
            .iter()
            .find(|(name, _)| keyword.eq_ignore_ascii_case(name))
    {
        apply(config, console, value);
    }
    optional_value(keyword, value, config, console);
    HandlerResult::Continue
}

/// `lastStatus`, `apiThreads`, and `log_ppm`: the keywords whose value is optional or whose
/// absence does something.
fn optional_value(
    keyword: &[u8],
    value: Option<&[u8]>,
    config: &mut Config,
    console: &mut dyn Console,
) {
    if keyword.eq_ignore_ascii_case(b"lastStatus") {
        if let Some(value) = value {
            config.debug.debug_last_status = low_i8(atoi(value));
            let line = format!("lastStatus: {}\n", config.debug.debug_last_status);
            console.err(line.as_bytes());
        } else {
            config.debug.debug_last_status = 1;
        }
    }
    if keyword.eq_ignore_ascii_case(b"apiThreads")
        && let Some(value) = value
    {
        config.api.api_thread_count = atoi(value);
    }
    if keyword.eq_ignore_ascii_case(b"log_ppm") {
        if let Some(value) = value {
            config.debug.devel_log_ppm = atoi(value);
        }
        if config.debug.devel_log_ppm == 0 {
            config.debug.devel_log_ppm = -1;
        }
    }
}
