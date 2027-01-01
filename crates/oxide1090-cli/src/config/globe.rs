// Copyright (C) 2026 Fred Clausen
// SPDX-License-Identifier: GPL-3.0-or-later
//
// Derived from readsb's `readsb.c` (`configSetDefaults`) and `readsb.h`
// (`struct _Modes`) at the parity commit a20dff7f031edd18586d47d5995aeb13865e5b87.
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

//! The globe, heatmap, state, and trace section of [`Config`](super::Config).
//!
//! Globe, heatmap, persistent state, and trace settings, plus the aircraft
//! hash size.

/// Globe, heatmap, state, and trace settings. Field names are readsb's C field names in snake case.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GlobeConfig {
    /// Persistent-state chunk size, in bytes.
    pub state_chunk_size: i64,
    /// Persistent-state chunk size used when reading.
    pub state_chunk_size_read: i64,
    /// Aircraft hash map size is `2^ac_hash_bits` (`--ac-hash-bits`).
    pub ac_hash_bits: i32,
    /// Aircraft hash bucket count, `1 << ac_hash_bits`.
    pub ac_buckets: i32,
    /// How many tracked aircraft stop new addresses from being created
    /// (`--max-aircraft`; 0 is no limit). Negative until `config_after_parse`
    /// resolves it from `net_ingest`.
    pub max_aircraft: i32,
    /// Directory to write traces to (`--write-globe-history`).
    pub globe_history_dir: Option<Vec<u8>>,
    /// Directory to write full traces to instead of the JSON directory.
    pub full_trace_dir: Option<Vec<u8>>,
    /// Directory the persistent state is written under (`--write-state`).
    pub state_parent_dir: Option<Vec<u8>>,
    /// Write traces; derived after parsing.
    pub write_traces: bool,
    /// Write state only on exit (`--write-state-only-on-exit`).
    pub state_only_on_exit: bool,
    /// Interval between state writes, in milliseconds.
    pub state_write_interval: i64,
    /// Current heatmap interval.
    pub heatmap_current_interval: i64,
    /// Heatmap interval per aircraft, in milliseconds.
    pub heatmap_interval: i64,
    /// Make a heatmap (`--heatmap`).
    pub heatmap: bool,
    /// Directory heatmaps are saved in.
    pub heatmap_dir: Option<Vec<u8>>,
    /// How long traces are kept in memory, in milliseconds; derived after parsing.
    pub keep_traces: i64,
    /// Maximum trace length; derived after parsing.
    pub trace_max: i32,
    /// Free trace slots at which allocation grows; derived after parsing.
    pub trace_reserve: i32,
    /// Recent trace points; derived after parsing.
    pub trace_recent_points: i32,
    /// Cached trace points; derived after parsing.
    pub trace_cache_points: i32,
    /// Trace points per chunk; derived after parsing.
    pub trace_chunk_points: i32,
    /// Largest trace chunk, in bytes; derived after parsing.
    pub trace_chunk_max_bytes: i32,
    /// Which traces are archived but not written to the run directory (`--json-trace-hist-only`).
    pub trace_hist_only: i32,
}

impl GlobeConfig {
    /// The value `configSetDefaults` leaves in every field of this section.
    pub(super) const fn defaults() -> Self {
        Self {
            state_chunk_size: 12 * 1024 * 1024,
            state_chunk_size_read: 12 * 1024 * 1024,
            ac_hash_bits: 14,
            ac_buckets: 16_384,
            // "set after option parsing": config_after_parse resolves it.
            max_aircraft: -1,
            globe_history_dir: None,
            full_trace_dir: None,
            state_parent_dir: None,
            write_traces: false,
            state_only_on_exit: false,
            state_write_interval: 3_600_000,
            heatmap_current_interval: -15,
            heatmap_interval: 60_000,
            heatmap: false,
            heatmap_dir: None,
            keep_traces: 0,
            trace_max: 0,
            trace_reserve: 0,
            trace_recent_points: 0,
            trace_cache_points: 0,
            trace_chunk_points: 0,
            trace_chunk_max_bytes: 0,
            trace_hist_only: 0,
        }
    }
}
