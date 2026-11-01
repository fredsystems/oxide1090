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

//! `--debug=<flags>` (`readsb.c:2357-2427`): one letter per debugging flag.
//!
//! Each byte of the argument is a flag letter, case-sensitive, in any order. Letters only ever set
//! flags, so repeating an option accumulates. An unknown byte prints a warning and parsing goes on
//! with the next byte; a multi-byte UTF-8 character therefore warns once per byte. `b` also turns
//! on `decode_all`, and `A` prints that it did.

use crate::argp::HandlerResult;
use crate::config::{Config, DebugConfig};
use crate::console::Console;

/// Applies every letter of `arg` in order.
pub(super) fn parse_debug(
    arg: &[u8],
    config: &mut Config,
    console: &mut dyn Console,
) -> HandlerResult {
    for letter in arg {
        apply_letter(*letter, config, console);
    }
    HandlerResult::Continue
}

/// One `case` of the C `switch (*arg)`.
fn apply_letter(letter: u8, config: &mut Config, console: &mut dyn Console) {
    match letter {
        b'A' => {
            config.debug.debug_acas = true;
            console.err(b"debug_ACAS enabled!\n");
        }
        b'b' => {
            config.debug.debug_bogus = true;
            config.decode.decode_all = true;
        }
        b'v' => config.debug.verbose = true,
        other => {
            if !set_flag(other, &mut config.debug) {
                console.err(&[b"Unknown debugging flag: ", &[other][..], b"\n"].concat());
            }
        }
    }
}

/// The letters that set exactly one flag; `false` for any other byte.
const fn set_flag(letter: u8, debug: &mut DebugConfig) -> bool {
    let flag = match letter {
        b'n' => &mut debug.debug_net,
        b'N' => &mut debug.debug_nextra,
        b'P' => &mut debug.debug_cpr,
        b'R' => &mut debug.debug_receiver,
        b'S' => &mut debug.debug_speed_check,
        b'G' => &mut debug.debug_garbage,
        b't' => &mut debug.debug_trace_alloc,
        b'T' => &mut debug.debug_trace_count,
        b'K' => &mut debug.debug_sample_counter,
        b'O' => &mut debug.debug_rough_receiver_location,
        b'U' => &mut debug.debug_db_json,
        b'a' => &mut debug.debug_api,
        b'C' => &mut debug.debug_recent,
        b's' => &mut debug.debug_squawk,
        b'p' => &mut debug.debug_ping,
        b'c' => &mut debug.debug_callsign,
        b'g' => &mut debug.debug_nogps,
        b'u' => &mut debug.debug_uuid,
        b'm' => &mut debug.debug_max_range,
        b'r' => &mut debug.debug_remove_stale_duration,
        b'X' => &mut debug.debug_receiver_range_limit,
        b'Y' => &mut debug.debug_yeet,
        b'7' => &mut debug.debug_7700,
        b'D' => &mut debug.debug_send_uuid,
        b'd' => &mut debug.debug_no_discard,
        b'y' => &mut debug.debug_position_timing,
        _ => return false,
    };
    *flag = true;
    true
}
