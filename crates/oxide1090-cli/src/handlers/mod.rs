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

//! `parse_opt` (`readsb.c:1694-2487`): what each option does to the [`Config`], one call per option, in
//! command-line order.
//!
//! The C function is one `switch` over the option key. Here it is split by what the options are:
//!
//! - `general`: every row of the `General options` group that `parse_opt` handles itself, in
//!   families (switches, settings, filters and focus, output files);
//! - `debug`: the `--debug` letter grammar;
//! - `devel`: the `--devel` keyword grammar;
//! - `net`: the `Network options` rows that are plain settings (ports, flags, numbers);
//! - `connector`: `--net-connector` (`make_net_connector`);
//! - `uuid`: `--uuid` and `--uuid-file`;
//! - `device`: `--device-type` and the options that go through `sdrHandleOption` (Beast, GNS HULC,
//!   `ifile`).
//!
//! A handler writes what C writes with `fprintf(stderr, ...)` to the [`Console`], at the same point in
//! the sequence, and reports the two ways `parse_opt` can end the run itself as
//! [`HandlerResult::Exit`] (`exit(1)`) and [`HandlerResult::Snip`] (`snipMode`, then `exit(0)`).
//!
//! # Numbers
//!
//! Option values go through `oxide1090-cparse`, which reproduces the C library's `atoi`, `atof`,
//! `strtol`, `strtoll`, and `strtoull`. Where C narrows or casts the result when it stores it
//! (`(int8_t) atoi(arg)`, `(int) strtoll(...)`, `(int64_t) (1000 * atof(arg))`, `(uint32_t)
//! strtol(...)`), the same narrowing or cast is applied, so values C cannot represent are stored as C
//! stores them. The float-to-integer casts C leaves undefined for NaN and out-of-range values come
//! from `oxide1090-cparse`, which gives the result of the reference build on the current target.

mod c_conversions;
mod connector;
mod debug;
mod devel;
mod device;
mod general;
mod net;
mod tokenize;
mod uuid;

/// readsb's `SECONDS`, `MINUTES`, and `HOURS` (`util.h:38-40`) as the `double` C converts them to when it
/// multiplies a parsed number by one.
const SECONDS: f64 = 1_000.0;
const MINUTES: f64 = 60_000.0;
const HOURS: f64 = 3_600_000.0;

use crate::argp::HandlerResult;
use crate::config::Config;
use crate::console::Console;
use crate::getopt::Getopt;
use crate::key::OptionKey;

/// readsb's `parse_opt`: applies the option `key`, with its argument `arg` (`optarg`), to `config`.
///
/// `getopt` is the scan that produced the option: `--filter-DF` truncates its own element of
/// `argv` the way C's `strtok_r` does, which later shows in the `invoked by:` line. An option that
/// takes an argument is always given one by [`argp_parse`](crate::argp_parse); a missing argument
/// is read as the empty string rather than a null pointer.
///
/// Returns [`HandlerResult::Continue`] when parsing goes on, [`HandlerResult::Unknown`] where C
/// returns `ARGP_ERR_UNKNOWN`, [`HandlerResult::Exit`] for a handler that calls `exit`, and
/// [`HandlerResult::Snip`] for `--snip`.
pub fn parse_opt(
    key: OptionKey,
    arg: Option<&[u8]>,
    config: &mut Config,
    getopt: &mut Getopt,
    console: &mut dyn Console,
) -> HandlerResult {
    let arg = arg.unwrap_or_default();
    match key {
        OptionKey::Debug => debug::parse_debug(arg, config, console),
        OptionKey::Devel => devel::parse_devel(arg, config, console),
        OptionKey::NetConnector => connector::parse(arg, config, console),
        OptionKey::Uuid | OptionKey::UuidFile => {
            if uuid::parse(key, arg, config, console) {
                HandlerResult::Continue
            } else {
                HandlerResult::Unknown
            }
        }
        _ => general::parse(key, arg, config, getopt, console)
            .or_else(|| net::parse(key, arg, config).then_some(HandlerResult::Continue))
            .or_else(|| device::parse(key, arg, config, console))
            .unwrap_or(HandlerResult::Unknown),
    }
}
