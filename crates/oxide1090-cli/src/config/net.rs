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

//! The networking section of [`Config`](super::Config).
//!
//! Networking: the `Network options` group of `--help`, the listen-port
//! strings, the outbound connectors, and the values derived from them.

/// One outbound `--net-connector` (`struct net_connector`), as far as parsing sets it.
///
/// `connect_string` is the first comma-separated token only: readsb tokenizes
/// the string in place, so the later tokens are cut off.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NetConnector {
    /// The connector argument, truncated at the first comma.
    pub connect_string: Option<Vec<u8>>,
    /// Primary address (first positional token).
    pub address: Option<Vec<u8>>,
    /// Primary address, kept when failing over.
    pub address0: Option<Vec<u8>>,
    /// Failover address (fourth positional token).
    pub address1: Option<Vec<u8>>,
    /// Primary port (second positional token).
    pub port: Option<Vec<u8>>,
    /// Primary port, kept when failing over.
    pub port0: Option<Vec<u8>>,
    /// Failover port (fifth positional token).
    pub port1: Option<Vec<u8>>,
    /// Protocol name (third positional token).
    pub protocol: Option<Vec<u8>>,
    /// The `uuid=` token, without the prefix.
    pub uuid: Option<Vec<u8>>,
    /// The `silent_fail` token was given.
    pub silent_fail: bool,
}

/// Networking settings. Field names are readsb's C field names in snake case.
#[derive(Debug, Clone, PartialEq)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "mirrors readsb's C flag fields at the command-line parse boundary; consuming tasks convert to domain enums (PLAN_02 Activation Decisions)"
)]
pub struct NetConfig {
    /// Signal tar1090 to use the readsb API (`--tar1090-use-api`).
    pub tar1090_use_api: bool,
    /// Forward the original message, not the CRC-corrected one (`--net-verbatim`).
    pub net_verbatim: bool,
    /// Forward the receiver ID (`--net-receiver-id`).
    pub net_receiver_id: bool,
    /// Send pings to Beast clients (`--net-receiver-id` sets it).
    pub ping: bool,
    /// This is a primary ingest node (`--net-ingest`).
    pub net_ingest: bool,
    /// Forward MLAT results to the Kinetic output port (`--net-kinetic-forward-mlat`).
    pub forward_mlat_kinetic: bool,
    /// Enable networking (`--net`).
    pub net: bool,
    /// Enable only networking; derived after parsing.
    pub net_only: bool,
    /// Apply Beast-reduce logic to SBS output (`--net-sbs-reduce`).
    pub sbs_reduce: bool,
    /// Apply Beast-reduce logic to ASTERIX output (`--net-asterix-reduce`).
    pub asterix_reduce: bool,
    /// Beast-reduce keeps all messages relevant to mlat-client.
    pub beast_reduce_optimize_mlat: bool,
    /// Minimum amount of buffered output data to flush, in bytes.
    pub net_output_flush_size: i32,
    /// Maximum size of output data; derived after parsing.
    pub writer_buf_size: i32,
    /// Beast-reduce position update interval, in milliseconds.
    pub net_output_beast_reduce_interval: i32,
    /// Beast-reduce: drop aircraft further than this, in metres.
    pub beast_reduce_filter_distance: f32,
    /// Beast-reduce: drop aircraft above this pressure altitude, in feet.
    pub beast_reduce_filter_altitude: f32,
    /// Outbound reconnection delay, in milliseconds.
    pub net_connector_delay: i64,
    /// TCP heartbeat interval, in milliseconds.
    pub net_heartbeat_interval: i32,
    /// Maximum delay between buffering output and sending it, in milliseconds.
    pub net_output_flush_interval: i32,
    /// Flush interval for Beast-reduce outputs; -1 means inherit `net_output_flush_interval`.
    pub net_output_flush_interval_beast_reduce: i32,
    /// Raw output listen ports.
    pub net_output_raw_ports: Option<Vec<u8>>,
    /// Raw input listen ports.
    pub net_input_raw_ports: Option<Vec<u8>>,
    /// UAT replay output listen ports.
    pub net_output_uat_replay_ports: Option<Vec<u8>>,
    /// UAT input listen ports.
    pub net_input_uat_ports: Option<Vec<u8>>,
    /// Planefinder input listen ports (no option sets it).
    pub net_input_planefinder_ports: Option<Vec<u8>>,
    /// SBS output listen ports.
    pub net_output_sbs_ports: Option<Vec<u8>>,
    /// SBS input listen ports.
    pub net_input_sbs_ports: Option<Vec<u8>>,
    /// JAERO SBS output listen ports.
    pub net_output_jaero_ports: Option<Vec<u8>>,
    /// JAERO SBS input listen ports.
    pub net_input_jaero_ports: Option<Vec<u8>>,
    /// Beast input listen ports.
    pub net_input_beast_ports: Option<Vec<u8>>,
    /// Beast output listen ports.
    pub net_output_beast_ports: Option<Vec<u8>>,
    /// Kinetic output listen ports.
    pub net_output_kinetic_ports: Option<Vec<u8>>,
    /// Kinetic output: ADS-B emitter categories to filter out.
    pub net_kinetic_filter_category: Option<Vec<u8>>,
    /// Kinetic output: ICAO addresses to filter out.
    pub net_kinetic_filter_hexcode: Option<Vec<u8>>,
    /// Beast-reduce output listen ports.
    pub net_output_beast_reduce_ports: Option<Vec<u8>>,
    /// ASTERIX output listen ports.
    pub net_output_asterix_ports: Option<Vec<u8>>,
    /// ASTERIX input listen ports.
    pub net_input_asterix_ports: Option<Vec<u8>>,
    /// JSON position output listen ports.
    pub net_output_json_ports: Option<Vec<u8>>,
    /// HTTP API listen port.
    pub net_output_api_ports: Option<Vec<u8>>,
    /// Garbage-receiver output listen ports; any non-null value enables garbage mode.
    pub garbage_ports: Option<Vec<u8>>,
    /// VRS JSON output listen ports.
    pub net_output_vrs_ports: Option<Vec<u8>>,
    /// VRS JSON output interval, in milliseconds.
    pub net_output_vrs_interval: i64,
    /// Minimum interval between JSON position outputs per aircraft, in milliseconds.
    pub net_output_json_interval: i64,
    /// Outbound connectors, in the order they were given (`net_connectors[0..net_connectors_count]`).
    pub net_connectors: Vec<NetConnector>,
    /// The receiver UUID, 48 bytes (`--uuid`, `--uuid-file`); readsb treats it as a C string.
    pub uuid: [u8; 48],
    /// IP address to bind listeners to.
    pub net_bind_address: Option<Vec<u8>>,
    /// JSON position output includes aircraft without a position.
    pub net_output_json_include_nopos: bool,
    /// JSON position output is emitted when wind is calculated.
    pub net_output_json_wind_triggered: bool,
    /// TCP output buffer size exponent (`--net-buffer`).
    pub net_sndbuf_size: i32,
    /// TCP output buffer size in bytes; derived after parsing.
    pub net_buf_size: i32,
    /// Size TCP buffers automatically.
    pub tcp_buffers_auto: bool,
}

impl NetConfig {
    /// The value `configSetDefaults` leaves in every field of this section.
    pub(super) fn defaults() -> Self {
        Self {
            tar1090_use_api: false,
            net_verbatim: false,
            net_receiver_id: false,
            ping: false,
            net_ingest: false,
            forward_mlat_kinetic: false,
            net: false,
            net_only: false,
            sbs_reduce: false,
            asterix_reduce: false,
            beast_reduce_optimize_mlat: false,
            net_output_flush_size: 1280,
            writer_buf_size: 0,
            net_output_beast_reduce_interval: 250,
            beast_reduce_filter_distance: 0.0,
            beast_reduce_filter_altitude: -1.0,
            net_connector_delay: 15_000,
            net_heartbeat_interval: 60_000,
            net_output_flush_interval: 50,
            net_output_flush_interval_beast_reduce: -1,
            net_output_raw_ports: Some(b"0".to_vec()),
            net_input_raw_ports: Some(b"0".to_vec()),
            net_output_uat_replay_ports: Some(b"0".to_vec()),
            net_input_uat_ports: Some(b"0".to_vec()),
            net_input_planefinder_ports: Some(b"0".to_vec()),
            net_output_sbs_ports: Some(b"0".to_vec()),
            net_input_sbs_ports: Some(b"0".to_vec()),
            net_output_jaero_ports: Some(b"0".to_vec()),
            net_input_jaero_ports: Some(b"0".to_vec()),
            net_input_beast_ports: Some(b"0".to_vec()),
            net_output_beast_ports: Some(b"0".to_vec()),
            net_output_kinetic_ports: Some(b"0".to_vec()),
            net_kinetic_filter_category: None,
            net_kinetic_filter_hexcode: None,
            net_output_beast_reduce_ports: Some(b"0".to_vec()),
            net_output_asterix_ports: None,
            net_input_asterix_ports: None,
            net_output_json_ports: Some(b"0".to_vec()),
            net_output_api_ports: Some(b"0".to_vec()),
            garbage_ports: None,
            net_output_vrs_ports: Some(b"0".to_vec()),
            net_output_vrs_interval: 5_000,
            net_output_json_interval: 0,
            net_connectors: Vec::new(),
            uuid: [0; 48],
            net_bind_address: None,
            net_output_json_include_nopos: false,
            net_output_json_wind_triggered: false,
            net_sndbuf_size: 1,
            net_buf_size: 0,
            tcp_buffers_auto: true,
        }
    }
}
