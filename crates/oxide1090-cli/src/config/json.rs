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

//! The file-output section of [`Config`](super::Config).
//!
//! File output: the JSON, binCraft, Prometheus, range outline, and Beast
//! dump knobs, and the `json_*` fields.

/// File output settings. Field names are readsb's C field names in snake case.
#[derive(Debug, Clone, PartialEq, Eq)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "mirrors readsb's C flag fields at the command-line parse boundary; consuming tasks convert to domain enums (PLAN_02 Activation Decisions)"
)]
pub struct JsonConfig {
    /// Write `receivers.json` (`--write-receiver-id-json`).
    pub net_receiver_id_json: bool,
    /// Write a range outline JSON file.
    pub outline_json: bool,
    /// Accuracy of the receiver location in JSON output: 0 none, 1 approximate, 2 exact, 3 and 4 coarser.
    pub json_location_accuracy: i8,
    /// Add long type, owner and year to `aircraft.json` (`--db-file-lt`).
    pub json_longtype: bool,
    /// Report the ground flag separately from the altitude in JSON.
    pub json_separate_ground: bool,
    /// Minimum position reliability for JSON output; -13 means unset.
    pub json_reliable: i32,
    /// Interval between rewrites of the JSON files, in milliseconds.
    pub json_interval: i64,
    /// How long the range outline retains data, in milliseconds.
    pub range_outline_duration: i64,
    /// Aircraft database file (`--db-file`).
    pub db_file: Option<Vec<u8>>,
    /// Directory to write JSON output to.
    pub json_dir: Option<Vec<u8>>,
    /// Directory to write compressed Beast dumps to (`--dump-beast`).
    pub dump_beast_dir: Option<Vec<u8>>,
    /// Beast dump file rotation interval, in seconds.
    pub dump_interval: i32,
    /// Beast dump compression level.
    pub dump_compression_level: i8,
    /// Prometheus output file (`--write-prom`).
    pub prom_file: Option<Vec<u8>>,
    /// Longest time a new position may be ignored for a trace, in milliseconds.
    pub json_trace_interval: i64,
    /// Write globe-indexed JSON files (`--write-json-globe-index`).
    pub json_globe_index: bool,
    /// File descriptor ACAS output is written to; -1 means none.
    pub acas_fd1: i32,
    /// Second file descriptor ACAS output is written to; -1 means none.
    pub acas_fd2: i32,
    /// Also write `aircraft.json` gzip-compressed (`--write-json-gzip`).
    pub json_gzip: bool,
    /// binCraft format version.
    pub bin_craft_version: u32,
    /// Write only binCraft: 1 for globe files, 2 for `aircraft.json` as well.
    pub only_bin: i8,
    /// Write the old gzip-compressed binCraft files.
    pub enable_bin_gz: bool,
}

impl JsonConfig {
    /// The value `configSetDefaults` leaves in every field of this section.
    pub(super) const fn defaults() -> Self {
        Self {
            net_receiver_id_json: false,
            outline_json: true,
            json_location_accuracy: 2,
            json_longtype: false,
            json_separate_ground: false,
            json_reliable: -13,
            json_interval: 1_000,
            range_outline_duration: 86_400_000,
            db_file: None,
            json_dir: None,
            dump_beast_dir: None,
            dump_interval: 3_600,
            dump_compression_level: 4,
            prom_file: None,
            json_trace_interval: 20_000,
            json_globe_index: false,
            acas_fd1: -1,
            acas_fd2: -1,
            json_gzip: false,
            bin_craft_version: 20_250_403,
            only_bin: 0,
            enable_bin_gz: false,
        }
    }
}
