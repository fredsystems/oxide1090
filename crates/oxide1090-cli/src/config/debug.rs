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

//! The debugging and development section of [`Config`](super::Config).
//!
//! Debugging and development knobs: every `debug_*` flag, `verbose`, the
//! `*_focus` filters, the fields only `--devel` sets, and `messageRateMult`.

/// Debugging and development settings. Field names are readsb's C field names in snake case.
#[derive(Debug, Clone, PartialEq)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "mirrors readsb's C flag fields at the command-line parse boundary; consuming tasks convert to domain enums (PLAN_02 Activation Decisions)"
)]
pub struct DebugConfig {
    /// `--debug=n`: network debugging.
    pub debug_net: bool,
    /// `--devel=debugSerial`: serial-port debugging.
    pub debug_serial: bool,
    /// `--devel=debugFlush`: output flush debugging.
    pub debug_flush: bool,
    /// `--debug=d`: do not discard messages.
    pub debug_no_discard: bool,
    /// `--debug=N`: extra network debugging.
    pub debug_nextra: bool,
    /// `--debug=P`: CPR debugging.
    pub debug_cpr: bool,
    /// `--debug=S`: speed-check debugging.
    pub debug_speed_check: bool,
    /// `--debug=G`: garbage-receiver debugging.
    pub debug_garbage: bool,
    /// `--debug=R`: receiver debugging.
    pub debug_receiver: bool,
    /// `--debug=O`: rough receiver location debugging.
    pub debug_rough_receiver_location: bool,
    /// `--debug=T`: trace-count debugging.
    pub debug_trace_count: bool,
    /// `--debug=t`: trace-allocation debugging.
    pub debug_trace_alloc: bool,
    /// `--debug=K`: sample-counter debugging.
    pub debug_sample_counter: bool,
    /// `--debug=U`: aircraft-database JSON debugging.
    pub debug_db_json: bool,
    /// `--debug=A`: ACAS debugging.
    pub debug_acas: bool,
    /// `--debug=a`: API debugging.
    pub debug_api: bool,
    /// `--debug=C`: recent-trace debugging.
    pub debug_recent: bool,
    /// `--debug=s`: squawk debugging.
    pub debug_squawk: bool,
    /// `--debug=p`: ping debugging.
    pub debug_ping: bool,
    /// `--debug=c`: callsign debugging.
    pub debug_callsign: bool,
    /// `--debug=g`: no-GPS debugging.
    pub debug_nogps: bool,
    /// `--debug=u`: UUID debugging.
    pub debug_uuid: bool,
    /// `--debug=b`: bogus-message debugging (also sets `decode_all`).
    pub debug_bogus: bool,
    /// `--debug=m`: maximum-range debugging.
    pub debug_max_range: bool,
    /// `--debug=r`: stale-removal debugging.
    pub debug_remove_stale_duration: bool,
    /// `--debug=X`: receiver range limit debugging.
    pub debug_receiver_range_limit: bool,
    /// `--debug=Y`: yeet debugging.
    pub debug_yeet: bool,
    /// `--debug=7`: squawk 7700 debugging.
    pub debug_7700: bool,
    /// `--debug=D`: send-UUID debugging.
    pub debug_send_uuid: bool,
    /// `--devel=provokeSegfault`: crash on purpose later in startup.
    pub debug_provoke_segfault: bool,
    /// `--debug=y`: position-timing debugging.
    pub debug_position_timing: bool,
    /// `--devel=lastStatus[,n]`: status debugging level.
    pub debug_last_status: i8,
    /// `--devel=debugGPS`: GPS debugging.
    pub debug_gps: bool,
    /// `--devel=debugPlanefinder`: Planefinder debugging.
    pub debug_planefinder: bool,
    /// `--devel=debugZstd`: zstd debugging.
    pub debug_zstd: bool,
    /// `--devel=legacy_history`: write the legacy history files.
    pub legacy_history: bool,
    /// Use zstd compression (`--devel=disableZstd` clears it).
    pub enable_zstd: bool,
    /// `--devel=incrementId`: use incrementing IDs.
    pub increment_id: bool,
    /// `--devel=omitGlobeFiles`: skip writing globe files.
    pub omit_globe_files: bool,
    /// `--devel=tar1090NoGlobe`: tell tar1090 there are no globe files.
    pub tar1090_no_globe: bool,
    /// Write ACAS CSV output (`--devel=disableAcasCsv` clears it).
    pub enable_acas_csv: bool,
    /// Write ACAS JSON output (`--devel=disableAcasJson` clears it).
    pub enable_acas_json: bool,
    /// `--devel=accept_synthetic`: accept synthetic time in beast dumps.
    pub dump_accept_synthetic_now: bool,
    /// `--devel=ignore_synthetic`: ignore synthetic time in beast dumps.
    pub dump_ignore_synthetic_now: bool,
    /// `--devel=ifile_no_synthetic`: no synthetic clock for `--ifile`.
    pub ifile_no_synthetic: bool,
    /// `--devel=sbs_extra_fields`: append RSSI and category to SBS output.
    pub sbs_extra_fields: bool,
    /// `--devel=json_age_fields`: add data ages to JSON output.
    pub json_age_fields: bool,
    /// `--debug=v`: verbose output.
    pub verbose: bool,
    /// `--devel=readProxy`: read PROXY protocol headers.
    pub read_proxy: bool,
    /// `--devel=enableClientsJson`: write `clients.json`.
    pub enable_clients_json: bool,
    /// `--devel=beast_forward_noforward`.
    pub beast_forward_noforward: bool,
    /// `--devel=beast_set_noforward_timestamp`.
    pub beast_set_noforward_timestamp: bool,
    /// `--devel=ingestLimitRate,n`: ingest rate limit.
    pub ingest_limit_rate: i32,
    /// `--devel=ingestLimitPositionRate,n`: position ingest rate limit.
    pub ingest_limit_position_rate: i32,
    /// Show CPR details for this ICAO address; 0xff123456 means none.
    pub cpr_focus: u32,
    /// Show trace details for this ICAO address; 0xff123456 means none.
    pub trace_focus: u32,
    /// Show leg-marking details for this ICAO address; 0xff123456 means none.
    pub leg_focus: u32,
    /// Only process messages from this receiver ID.
    pub receiver_focus: u64,
    /// `--devel=forwardMinMessages,n`: minimum messages before forwarding.
    pub net_forward_min_messages: u32,
    /// Ping reduce threshold, in milliseconds (`--devel=ping_reject,n` sets it to `n / 2`).
    pub ping_reduce: i32,
    /// `--devel=ping_reject,n`: ping reject threshold, in milliseconds.
    pub ping_reject: i32,
    /// `--devel=log_usb_jitter,n`: USB jitter logging.
    pub log_usb_jitter: i32,
    /// `--devel=log_ppm[,n]`: PPM logging.
    pub devel_log_ppm: i32,
    /// `--devel=traceLast,n`: most recent trace points kept; zeroed after parsing without a globe history dir.
    pub trace_last_max: i32,
    /// `--devel=beforeLandHighRes,n`: high-resolution trace points before landing.
    pub before_land_high_res: i32,
    /// `--devel=afterGroundTransitionHighRes,n`: high-resolution period after a ground transition, in milliseconds.
    pub after_ground_transition_high_res: i32,
    /// `--devel=mlatForceDistance,x`: MLAT force distance, in metres.
    pub mlat_force_distance: f64,
    /// `--devel=mlatForceInterval,x`: MLAT force interval, in milliseconds.
    pub mlat_force_interval: i64,
    /// `--devel=beast_dated_dirs`: organise captures into dated subdirectories.
    pub beast_dated_dirs: bool,
    /// `--devel=dump_reduce`: dump only Beast data that would be sent by Beast-reduce.
    pub dump_reduce: bool,
    /// `--devel=sbs_override_squawk,n`: squawk SBS output reports instead.
    pub sbs_override_squawk: i32,
    /// `--devel=messageRateMult,x`: message rate multiplier.
    pub message_rate_mult: f32,
}

impl DebugConfig {
    /// The value `configSetDefaults` leaves in every field of this section.
    pub(super) const fn defaults() -> Self {
        Self {
            debug_net: false,
            debug_serial: false,
            debug_flush: false,
            debug_no_discard: false,
            debug_nextra: false,
            debug_cpr: false,
            debug_speed_check: false,
            debug_garbage: false,
            debug_receiver: false,
            debug_rough_receiver_location: false,
            debug_trace_count: false,
            debug_trace_alloc: false,
            debug_sample_counter: false,
            debug_db_json: false,
            debug_acas: false,
            debug_api: false,
            debug_recent: false,
            debug_squawk: false,
            debug_ping: false,
            debug_callsign: false,
            debug_nogps: false,
            debug_uuid: false,
            debug_bogus: false,
            debug_max_range: false,
            debug_remove_stale_duration: false,
            debug_receiver_range_limit: false,
            debug_yeet: false,
            debug_7700: false,
            debug_send_uuid: false,
            debug_provoke_segfault: false,
            debug_position_timing: false,
            debug_last_status: 0,
            debug_gps: false,
            debug_planefinder: false,
            debug_zstd: false,
            legacy_history: false,
            enable_zstd: true,
            increment_id: false,
            omit_globe_files: false,
            tar1090_no_globe: false,
            enable_acas_csv: true,
            enable_acas_json: true,
            dump_accept_synthetic_now: false,
            dump_ignore_synthetic_now: false,
            ifile_no_synthetic: false,
            sbs_extra_fields: false,
            json_age_fields: false,
            verbose: false,
            read_proxy: false,
            enable_clients_json: false,
            beast_forward_noforward: false,
            beast_set_noforward_timestamp: false,
            ingest_limit_rate: 5420,
            ingest_limit_position_rate: 300,
            cpr_focus: 0xff12_3456,
            trace_focus: 0xff12_3456,
            leg_focus: 0xff12_3456,
            receiver_focus: 0,
            net_forward_min_messages: 0,
            ping_reduce: 1500,
            ping_reject: 3000,
            log_usb_jitter: 0,
            devel_log_ppm: 0,
            trace_last_max: 96,
            before_land_high_res: 128,
            after_ground_transition_high_res: 60_000,
            mlat_force_distance: 25_000.0,
            mlat_force_interval: 30_000,
            beast_dated_dirs: false,
            dump_reduce: false,
            sbs_override_squawk: -1,
            message_rate_mult: 1.0,
        }
    }
}
