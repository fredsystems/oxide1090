// Copyright (C) 2026 Fred Clausen
// SPDX-License-Identifier: GPL-3.0-or-later
//
// Derived from readsb's `readsb.c / track.h` at the parity commit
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

//! `configAfterParse` (`readsb.c:2578-2783`): the values readsb derives from the parsed command line,
//! and the checks it runs on them, in C's order.
//!
//! The twenty steps, with the functions that carry them out:
//!
//! 1. `sdr_buf_samples`, 2. `track_expire_max`: `after_parse`;
//! 3. the gain: `parse_gain_opt`;
//! 4. and 5. which traces are kept and how big their buffers are: `derive_traces`;
//! 6. to 8. the processor count, the preamble threshold, `decode_all`: `derive_decoding`;
//! 9. viewadsb's default connector: `activate_default_connector`;
//! 10. the heatmap check: `check_heatmap`;
//! 11. to 15. the receiver location and what depends on it: `derive_location`;
//! 16. to 18. network flush, buffer, and reconnect clamps: `clamp_network`;
//! 19. the device and network mode, which can end the run: `select_mode`;
//! 20. the descriptor budget: `split_descriptors`.
//!
//! Where C's `int` arithmetic would overflow (undefined behaviour that GCC compiles to wrapping), the
//! result wraps. `configAfterParse`'s `__arm__`-only block (`readsb.c:2641-2647`) is not reproduced:
//! oxide1090 targets `x86_64` and `aarch64`, where it is not compiled in.
//!
//! The directories readsb creates once the configuration is final (`mkdir`, `state_dir`) belong to its
//! `main`, not to this function, and are not done here.

use crate::config::{Config, SdrType};
use crate::console::Console;
use crate::gain::parse_gain_opt;
use crate::getopt::{Getopt, Ordering};
use crate::handlers::parse_opt;
use crate::host::HostLimits;
use crate::key::OptionKey;
use crate::personality::Personality;

/// readsb's `SECONDS`, `MINUTES`, `HOURS` (`util.h:38-40`), in milliseconds.
const SECONDS: i64 = 1_000;
const MINUTES: i64 = 60 * SECONDS;
const HOURS: i64 = 60 * MINUTES;

/// `TRACK_EXPIRE_LONG` (`track.h:71`).
const TRACK_EXPIRE_LONG: i64 = 180 * SECONDS;

/// `SFOUR` (`track.h:246`): trace points are stored in groups of four.
const SFOUR: i32 = 4;

/// `sizeof(fourState)` (`track.h:248`): one group of four trace points, as the reference build lays
/// it out (`--structs` prints 175).
const FOUR_STATE_BYTES: i64 = 175;

/// `TRACE_RECENT_POINTS` and `TRACE_CACHE_EXTRA` (`globe_index.h:27`, `32`).
const TRACE_RECENT_POINTS: i32 = 92;
const TRACE_CACHE_EXTRA: i32 = 8;

/// `PREAMBLE_THRESHOLD_DEFAULT` (`demod_2400.h:31`).
const PREAMBLE_THRESHOLD_DEFAULT: u32 = 58;

/// `BADDR` (`readsb.h:301`): the "unset" value of the focus options.
const BADDR: u32 = 0xff12_3456;

/// `MODES_OUT_FLUSH_INTERVAL` (`readsb.h:143`): the largest flush interval, in milliseconds.
const MODES_OUT_FLUSH_INTERVAL: i32 = 500;

/// `MODES_NET_SNDBUF_SIZE` and `MODES_NET_SNDBUF_MAX` (`readsb.h:145-146`).
const MODES_NET_SNDBUF_SIZE: i32 = 8 * 1024;
const MODES_NET_SNDBUF_MAX: i32 = 7;

/// Net-connector delay limits, in milliseconds (`readsb.c:2755-2760`).
const NET_CONNECTOR_DELAY_MIN: i64 = 50;
const NET_CONNECTOR_DELAY_MAX: i64 = 600 * SECONDS;

/// The connector viewadsb uses when no `--net-connector` is given (`readsb.c:2507`).
const VIEWADSB_DEFAULT_CONNECTOR: &[u8] = b"127.0.0.1,30005,beast_in";

/// `maxRange` at or above this is too far to use the receiver location as a reference
/// (`1852 * 800` metres, `readsb.c:2704`).
const USER_LOCATION_REF_MAX_RANGE: f64 = 1_481_600.0;

/// How `after_parse` ended.
#[derive(Debug, Clone, PartialEq)]
pub enum AfterParse {
    /// The configuration is final; readsb carries on to `modesInit`.
    Run(Box<Config>),
    /// readsb stops here and exits with this status (`cleanup_and_exit`).
    Exit(u8),
}

/// `configAfterParse`: derives the remaining configuration from the parsed `config` and validates it,
/// writing C's messages to `console` in C's order.
///
/// `host` supplies the processor count (`sched_getaffinity`). The only way to end the run is the
/// `No networking or SDR input selected, exiting!` check, which yields `AfterParse::Exit(1)`.
#[must_use]
pub fn after_parse(mut config: Config, host: &HostLimits, console: &mut dyn Console) -> AfterParse {
    config.device.sdr_buf_samples = config.device.sdr_buf_size / 2;
    config.receiver.track_expire_max = config
        .receiver
        .track_expire_jaero
        .wrapping_add(TRACK_EXPIRE_LONG)
        .wrapping_add(MINUTES);

    if config.device.sdr_type == SdrType::RtlSdr && config.device.gain_arg.is_none() {
        parse_gain_opt(b"auto", &mut config.device, console);
    } else if let Some(gain_arg) = config.device.gain_arg.take() {
        parse_gain_opt(&gain_arg, &mut config.device, console);
    }

    derive_traces(&mut config, console);
    derive_decoding(&mut config, host);
    activate_default_connector(&mut config, console);
    check_heatmap(&mut config, console);
    derive_location(&mut config, console);
    clamp_network(&mut config, console);
    if select_mode(&mut config, console).is_err() {
        return AfterParse::Exit(1);
    }
    split_descriptors(&mut config);
    AfterParse::Run(Box::new(config))
}

/// `alignSFOUR` (`track.h:262`): `value` rounded up to a multiple of `SFOUR`.
const fn align_sfour(value: i32) -> i32 {
    (value.wrapping_add(SFOUR - 1) / SFOUR).wrapping_mul(SFOUR)
}

/// The low 32 bits of `value`, as a C implicit `int64_t` to `int` conversion keeps them.
const fn low_i32(value: i64) -> i32 {
    let [a, b, c, d, ..] = value.to_le_bytes();
    i32::from_le_bytes([a, b, c, d])
}

/// Steps 4 and 5 (`readsb.c:2589-2635`): how long traces are kept and the sizes derived from it.
fn derive_traces(config: &mut Config, console: &mut dyn Console) {
    let has_history_dir = config.globe.globe_history_dir.is_some();
    if config.json.json_globe_index || has_history_dir {
        config.globe.keep_traces = 24 * HOURS + 60 * MINUTES;
        config.globe.write_traces = true;
    } else if config.globe.heatmap || config.debug.trace_focus != BADDR {
        config.globe.keep_traces = 35 * MINUTES;
    }
    let last_max = config.debug.trace_last_max;
    config.debug.trace_last_max = if has_history_dir && last_max > 0 {
        if last_max % SFOUR == 0 {
            last_max
        } else {
            (last_max / SFOUR + 1).wrapping_mul(SFOUR)
        }
    } else {
        0
    };

    let seconds_kept = config.globe.keep_traces.wrapping_add(HOURS) / 1000;
    config.globe.trace_max = align_sfour(low_i32(seconds_kept.wrapping_mul(3)));
    config.globe.trace_reserve = align_sfour(16);

    let mut chunk_points = align_sfour(2 * 64);
    let mut chunk_max_bytes: i32 = 16 * 1024;
    config.json.json_trace_interval = config.json.json_trace_interval.max(1);
    if config.json.json_trace_interval < 4 * SECONDS {
        chunk_points = align_sfour(chunk_points.wrapping_mul(2));
        chunk_max_bytes = chunk_max_bytes.wrapping_mul(2);
    }
    config.globe.trace_recent_points = align_sfour(TRACE_RECENT_POINTS);
    config.globe.trace_cache_points =
        align_sfour(config.globe.trace_recent_points + TRACE_CACHE_EXTRA);
    chunk_points = chunk_points.max(config.globe.trace_recent_points);
    config.globe.trace_chunk_points = chunk_points;
    config.globe.trace_chunk_max_bytes = chunk_max_bytes;

    if config.debug.verbose {
        let four_states = i64::from(chunk_points.wrapping_add(SFOUR - 1) / SFOUR);
        let line = format!(
            "traceChunkPoints: {chunk_points} size: {} traceChunkMaxBytes {chunk_max_bytes}\n",
            four_states * FOUR_STATE_BYTES
        );
        console.err(line.as_bytes());
    }
}

/// Steps 6 to 8 (`readsb.c:2637-2661`): the processor count, the default preamble threshold, and the
/// two decoding flags that follow from others.
fn derive_decoding(config: &mut Config, host: &HostLimits) {
    config.host.num_procs = host.num_procs.max(1);
    if config.decode.preamble_threshold == 0 {
        config.decode.preamble_threshold = PREAMBLE_THRESHOLD_DEFAULT;
    }
    if config.decode.mode_ac {
        config.decode.mode_ac_auto = false;
    }
    if !config.decode.quiet {
        config.decode.decode_all = true;
    }
}

/// Step 9 (`readsb.c:2663`): viewadsb with no connector of its own uses the default one. C stashes
/// that connector in slot 0 before parsing and a user connector overwrites it; here the list stays
/// empty until this point, which gives the same list.
fn activate_default_connector(config: &mut Config, console: &mut dyn Console) {
    if config.personality == Personality::Viewadsb && config.net.net_connectors.is_empty() {
        let mut scan = Getopt::new(Vec::new(), Ordering::Permute);
        // The default connector is well formed, so the handler reports nothing and always continues.
        let _outcome = parse_opt(
            OptionKey::NetConnector,
            Some(VIEWADSB_DEFAULT_CONNECTOR),
            config,
            &mut scan,
            console,
        );
    }
}

/// Step 10 (`readsb.c:2667-2672`): a heatmap needs somewhere to be written.
fn check_heatmap(config: &mut Config, console: &mut dyn Console) {
    if config.globe.heatmap
        && config.globe.globe_history_dir.is_none()
        && config.globe.heatmap_dir.is_none()
    {
        console.err(
            b"Heatmap requires globe history dir or heatmap dir to be set, disabling heatmap!\n",
        );
        config.globe.heatmap = false;
    }
}

/// Steps 11 to 15 (`readsb.c:2674-2711`): the receiver location, and the outline, reliability and
/// persistence settings that depend on it.
fn derive_location(config: &mut Config, console: &mut dyn Console) {
    let receiver = &mut config.receiver;
    // Every comparison is false for NaN, so a NaN coordinate is accepted as valid.
    if receiver.f_user_lat > 90.0
        || receiver.f_user_lat < -90.0
        || receiver.f_user_lon > 360.0
        || receiver.f_user_lon < -180.0
    {
        let mut line = b"INVALID lat: ".to_vec();
        line.extend_from_slice(c_string(receiver.lat_string.as_deref()));
        line.extend_from_slice(b", lon: ");
        line.extend_from_slice(c_string(receiver.lon_string.as_deref()));
        line.push(b'\n');
        console.err(&line);
        receiver.f_user_lat = 0.0;
        receiver.f_user_lon = 0.0;
    } else if receiver.f_user_lon > 180.0 {
        receiver.f_user_lon -= 360.0;
    }
    if receiver.f_user_lat != 0.0 || receiver.f_user_lon != 0.0 {
        receiver.user_location_valid = true;
        adjust_user_location_accuracy(config, console);
    }

    let valid = config.receiver.user_location_valid;
    if !valid || config.json.json_dir.is_none() || config.json.json_location_accuracy == 0 {
        config.json.outline_json = false;
    }
    let has_range = config.receiver.max_range != 0.0;
    if config.json.json_reliable == -13 {
        config.json.json_reliable = if valid && has_range { 1 } else { 2 };
    }
    if config.globe.max_aircraft < 0 {
        // aggregators track the whole world, a single receiver only a few thousand aircraft
        config.globe.max_aircraft = if config.net.net_ingest { 0 } else { 100_000 };
    }

    config.receiver.user_location_ref =
        valid && has_range && config.receiver.max_range < USER_LOCATION_REF_MAX_RANGE;

    if config.receiver.position_persistence < config.json.json_reliable {
        config.receiver.position_persistence = config.json.json_reliable.max(0);
        let line = format!(
            "position-persistence must be >= json-reliable! setting position-persistence: {}\n",
            config.receiver.position_persistence
        );
        console.err(line.as_bytes());
    }
}

/// What `printf("%s")` prints for a `char *`: the bytes, or `(null)`.
fn c_string(value: Option<&[u8]>) -> &[u8] {
    value.unwrap_or(b"(null)")
}

/// `adjustUserLocationAccuracy(VERBOSE)` (`readsb.c:75-97`): rounds the location to the accuracy
/// `--json-location-accuracy` allows and reports it. An accuracy C does not know becomes 0.
fn adjust_user_location_accuracy(config: &mut Config, console: &mut dyn Console) {
    let (description, scale) = match config.json.json_location_accuracy {
        2 => ("exact", None),
        1 => ("rounded to 2 decimals", Some(1e2)),
        3 => ("rounded to 1 decimal", Some(1e1)),
        4 => ("rounded to 0 decimals", Some(1e0)),
        _ => {
            config.json.json_location_accuracy = 0;
            ("rounded to 0 decimals, only used internally", Some(1e0))
        }
    };
    if let Some(scale) = scale {
        let receiver = &mut config.receiver;
        receiver.f_user_lat = (receiver.f_user_lat * scale).round_ties_even() / scale;
        receiver.f_user_lon = (receiver.f_user_lon * scale).round_ties_even() / scale;
    }
    let line = format!(
        "Using lat: {}, lon: {} (location accuracy: {description})\n",
        c_fixed6(config.receiver.f_user_lat),
        c_fixed6(config.receiver.f_user_lon),
    );
    console.err(line.as_bytes());
}

/// `printf("%.6f")` of a finite `value` or NaN. glibc prints NaN as `nan` or `-nan` by its sign.
fn c_fixed6(value: f64) -> String {
    if value.is_nan() {
        String::from(if value.is_sign_negative() {
            "-nan"
        } else {
            "nan"
        })
    } else {
        format!("{value:.6}")
    }
}

/// Steps 16 to 18 (`readsb.c:2713-2760`): clamps on the network flush, buffer, and reconnect settings
/// and the buffer sizes derived from them.
fn clamp_network(config: &mut Config, console: &mut dyn Console) {
    let net = &mut config.net;
    net.net_output_flush_size = net.net_output_flush_size.max(750);
    net.net_output_flush_interval = net
        .net_output_flush_interval
        .clamp(0, MODES_OUT_FLUSH_INTERVAL);
    // The SDR code runs the network tasks about every 50 ms, so it flushes on every call.
    let sdr_type = config.device.sdr_type;
    let serial_beast = matches!(sdr_type, SdrType::ModesBeast | SdrType::Gns);
    if net.net_output_flush_interval < 51 && sdr_type != SdrType::None && !serial_beast {
        net.net_output_flush_interval = 0;
    }
    if net.net_output_flush_interval_beast_reduce < 0 {
        net.net_output_flush_interval_beast_reduce = net.net_output_flush_interval;
    }

    if net.net_sndbuf_size > MODES_NET_SNDBUF_MAX {
        let line = format!(
            "automatically clamping --net-buffer to 7 which is {} bytes\n",
            MODES_NET_SNDBUF_SIZE << MODES_NET_SNDBUF_MAX
        );
        console.err(line.as_bytes());
        net.net_sndbuf_size = MODES_NET_SNDBUF_MAX;
    }
    if net.net_sndbuf_size < 0 {
        let line = format!(
            "automatically clamping --net-buffer to 0 which is {MODES_NET_SNDBUF_SIZE} bytes\n"
        );
        console.err(line.as_bytes());
        net.net_sndbuf_size = 0;
    }
    net.net_buf_size = MODES_NET_SNDBUF_SIZE << net.net_sndbuf_size;
    net.writer_buf_size = (8 * 1024).max(net.net_output_flush_size.wrapping_mul(2));
    if net.writer_buf_size > net.net_buf_size {
        net.net_buf_size = net.writer_buf_size;
    }

    net.net_connector_delay = net
        .net_connector_delay
        .clamp(NET_CONNECTOR_DELAY_MIN, NET_CONNECTOR_DELAY_MAX);
}

/// The run cannot continue: no network and no SDR input was selected.
struct NothingToRun;

/// Step 19 (`readsb.c:2762-2774`): what the device type implies for networking, and the one check
/// that ends the run.
fn select_mode(config: &mut Config, console: &mut dyn Console) -> Result<(), NothingToRun> {
    let net = &mut config.net;
    match config.device.sdr_type {
        SdrType::None => {
            if net.net {
                net.net_only = true;
            }
            if !net.net_only {
                console.err(
                    b"No networking or SDR input selected, exiting! Try '--device-type rtlsdr'! See 'readsb --help'\n",
                );
                return Err(NothingToRun);
            }
        }
        SdrType::ModesBeast | SdrType::Gns => {
            net.net = true;
            net.net_only = true;
        }
        _ => net.net_only = false,
    }
    Ok(())
}

/// Step 20 (`readsb.c:2776-2782`): the API takes half of the descriptor budget, if it is on.
const fn split_descriptors(config: &mut Config) {
    let max_fds = config.host.max_fds;
    if config.api.api {
        config.host.max_fds_api = max_fds / 2;
        config.host.max_fds_net = max_fds / 2;
    } else {
        config.host.max_fds_api = 0;
        config.host.max_fds_net = max_fds;
    }
}
