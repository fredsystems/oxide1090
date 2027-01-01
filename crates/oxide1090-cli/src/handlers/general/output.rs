// Copyright (C) 2026 Fred Clausen
// SPDX-License-Identifier: GPL-3.0-or-later
//
// Derived from readsb's `readsb.c` (`parse_opt`) at the parity commit
// a20dff7f031edd18586d47d5995aeb13865e5b87. The notices of the original follow.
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

//! The General options that configure what readsb writes: the json, prom, globe-history, state,
//! heatmap, full-trace, and beast-dump locations, and the json and trace tuning values.
//!
//! The locations are `strdup`ed: a later option replaces an earlier one. Nothing is opened or
//! created at parse time.

use oxide1090_cparse::{atof, atoi, c_double_to_i64_trunc};

use crate::argp::HandlerResult;
use crate::config::Config;
use crate::console::Console;
use crate::handlers::SECONDS;
use crate::handlers::c_conversions::low_i8;
use crate::handlers::tokenize::tokenize_commas;
use crate::key::OptionKey;

/// `--db-file`'s magic value and the path it stands for.
const DB_FILE_TAR1090: &[u8] = b"tar1090";
const DB_FILE_TAR1090_PATH: &[u8] = b"/usr/local/share/tar1090/git-db/aircraft.csv.gz";

/// The smallest `--write-json-every` readsb accepts, in milliseconds (`0.1s`).
const JSON_INTERVAL_MINIMUM: i64 = 100;

/// `--write-state-every` is rejected below 59 seconds (the message says 60), in milliseconds.
const STATE_INTERVAL_MINIMUM: i64 = 59_000;

/// `--ac-hash-bits` is clamped to this range.
const AC_HASH_BITS_MIN: i32 = 8;
const AC_HASH_BITS_MAX: i32 = 24;

/// Applies `key` if it is a General output option other than `--write-state-every`; `false`
/// when it is not.
pub(super) fn parse(key: OptionKey, arg: &[u8], config: &mut Config) -> bool {
    locations(key, arg, config) || json(key, arg, config) || globe(key, arg, config)
}

/// The options that store a path (`readsb.c:1843-1858`, `1875-1878`, `1890-1893`, `1950-1953`).
fn locations(key: OptionKey, arg: &[u8], config: &mut Config) -> bool {
    let text = Some(arg.to_vec());
    match key {
        OptionKey::JsonDir => config.json.json_dir = text,
        OptionKey::PromFile => config.json.prom_file = text,
        OptionKey::GlobeHistoryDir => config.globe.globe_history_dir = text,
        OptionKey::StateDir => config.globe.state_parent_dir = text,
        OptionKey::HeatmapDir => config.globe.heatmap_dir = text,
        OptionKey::FullTraceDir => config.globe.full_trace_dir = text,
        OptionKey::DbFile => config.json.db_file = db_file(arg),
        _ => return false,
    }
    true
}

/// `--db-file` (`readsb.c:1926-1937`): `tar1090` stands for readsb's usual path, and an empty
/// path or `none` disables the database.
fn db_file(arg: &[u8]) -> Option<Vec<u8>> {
    let path = if arg == DB_FILE_TAR1090 {
        DB_FILE_TAR1090_PATH
    } else {
        arg
    };
    if path.is_empty() || path == b"none" {
        None
    } else {
        Some(path.to_vec())
    }
}

/// The json value options (`readsb.c:1894-1900`, `1909-1922`, `1944-1946`).
fn json(key: OptionKey, arg: &[u8], config: &mut Config) -> bool {
    match key {
        OptionKey::JsonTime => {
            let interval = c_double_to_i64_trunc(SECONDS * atof(arg));
            config.json.json_interval = interval.max(JSON_INTERVAL_MINIMUM);
        }
        OptionKey::JsonLocAcc => config.json.json_location_accuracy = low_i8(atoi(arg)),
        OptionKey::JsonOnlyBin => config.json.only_bin = low_i8(atoi(arg)),
        OptionKey::JsonReliable => config.json.json_reliable = atoi(arg).clamp(-1, 4),
        OptionKey::JsonSeparateGround => config.json.json_separate_ground = atoi(arg) != 0,
        OptionKey::JsonTraceInt => {
            config.json.json_trace_interval = c_double_to_i64_trunc(SECONDS * atof(arg));
        }
        _ => return false,
    }
    true
}

/// The globe, trace, heatmap, and beast-dump value options (`readsb.c:1850-1854`, `1859-1874`,
/// `1947-1949`, `1957-1966`).
fn globe(key: OptionKey, arg: &[u8], config: &mut Config) -> bool {
    match key {
        OptionKey::Heatmap => heatmap(arg, config),
        OptionKey::DumpBeastDir => dump_beast(arg, config),
        OptionKey::JsonTraceHistOnly => {
            config.globe.trace_hist_only = i32::from(low_i8(atoi(arg)));
        }
        OptionKey::AcHashBits => ac_hash_bits(arg, config),
        OptionKey::MaxAircraft => {
            config.globe.max_aircraft = atoi(arg).max(0);
        }
        _ => return false,
    }
    true
}

/// `--heatmap`: turns the heatmap on; the interval changes only for a positive number.
fn heatmap(arg: &[u8], config: &mut Config) {
    config.globe.heatmap = true;
    if atof(arg) > 0.0 {
        config.globe.heatmap_interval = c_double_to_i64_trunc(SECONDS * atof(arg));
    }
}

/// `--dump-beast <dir>[,<interval>[,<compressionLevel>]]`: the directory is the first field, even
/// when empty; the interval and level change only when their field is present, and the level is
/// narrowed to `int8_t`. Turns networking on.
fn dump_beast(arg: &[u8], config: &mut Config) {
    let tokens = tokenize_commas(arg);
    let Some(directory) = tokens.first() else {
        return;
    };
    config.json.dump_beast_dir = Some(directory.to_vec());
    if let Some(interval) = tokens.get(1) {
        config.json.dump_interval = atoi(interval);
    }
    if let Some(level) = tokens.get(2) {
        config.json.dump_compression_level = low_i8(atoi(level));
    }
    config.net.net = true;
}

/// `--ac-hash-bits`: clamped to `8..=24`; the bucket count is recomputed from it.
fn ac_hash_bits(arg: &[u8], config: &mut Config) {
    let bits = atoi(arg).clamp(AC_HASH_BITS_MIN, AC_HASH_BITS_MAX);
    config.globe.ac_hash_bits = bits;
    config.globe.ac_buckets = 1_i32 << bits;
}

/// `--write-state-every` (`readsb.c:1882-1889`): below 59 seconds readsb prints an error and exits 1
/// on the spot, with none of the usual `Error parsing` lines.
///
/// `(int64_t) (atof(arg) * 1.0 * SECONDS)`; `* 1.0` changes nothing.
pub(super) fn state_interval(
    arg: &[u8],
    config: &mut Config,
    console: &mut dyn Console,
) -> HandlerResult {
    config.globe.state_write_interval = c_double_to_i64_trunc(atof(arg) * SECONDS);
    if config.globe.state_write_interval < STATE_INTERVAL_MINIMUM {
        console.err(
            &[
                b"ERROR: --write-state-every less than 60 seconds (specified: ",
                arg,
                b")\n",
            ]
            .concat(),
        );
        return HandlerResult::Exit(1);
    }
    HandlerResult::Continue
}
