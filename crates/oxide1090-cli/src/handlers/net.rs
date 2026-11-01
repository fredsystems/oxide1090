// Copyright (C) 2026 Fred Clausen
// SPDX-License-Identifier: GPL-3.0-or-later
//
// Derived from readsb's `readsb.c` (`parse_opt`) at the parity commit
// 6a8287d7ad275fd3663918c74e6a7c2765b06a7e. The notices of the original follow.
//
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

//! The `Network options` rows of `parse_opt` that are plain settings (`readsb.c:1730-1735` and
//! `1970-2135`, 2162-2164): listen-port strings, flags, and numbers.
//!
//! `--net-connector` ([`connector`](super::connector)), `--uuid` and `--uuid-file`
//! ([`uuid`](super::uuid)) are their own modules. `--net-receiver-id-json`
//! (`--write-receiver-id-json`) sits in the `General options` group and is handled with it.
//!
//! The listen-port options store their argument unchanged (`strdup`; a repeat replaces the earlier
//! value, it does not add to it). Numbers go through `oxide1090-cparse` with the narrowing C applies
//! where it stores them; every float-to-integer conversion and its result for NaN and out-of-range
//! values is the one in `oxide1090-cparse` (`x86_64`: `INT64_MIN`, aarch64: saturate, NaN to 0).

use oxide1090_cparse::{atof, atoi, c_double_to_i64_trunc};

use crate::config::{Config, NetConfig};
use crate::handlers::SECONDS;
use crate::handlers::c_conversions::{float_from_double, low_i32, reinterpret_u32};
use crate::key::OptionKey;

/// `--net-beast-reduce-interval` is capped at this many milliseconds (`readsb.c:2049`).
const BEAST_REDUCE_INTERVAL_MAX: i32 = 15_000;

/// Applies a `Network options` setting. Returns `false` when `key` is not one of them.
pub(super) fn parse(key: OptionKey, arg: &[u8], config: &mut Config) -> bool {
    if let Some(field) = string_field(key, &mut config.net) {
        *field = Some(arg.to_vec());
        if key == OptionKey::NetApiPorts {
            config.api.api = true;
        }
        return true;
    }
    flags(key, config) || numbers(key, arg, config) || intervals(key, arg, config)
}

/// The field a `strdup(arg)` option stores into.
const fn string_field(key: OptionKey, net: &mut NetConfig) -> Option<&mut Option<Vec<u8>>> {
    Some(match key {
        OptionKey::NetUatReplayPorts => &mut net.net_output_uat_replay_ports,
        OptionKey::NetUatInPorts => &mut net.net_input_uat_ports,
        OptionKey::NetRoPorts => &mut net.net_output_raw_ports,
        OptionKey::NetRiPorts => &mut net.net_input_raw_ports,
        OptionKey::NetBoPorts => &mut net.net_output_beast_ports,
        OptionKey::NetBiPorts => &mut net.net_input_beast_ports,
        OptionKey::NetKineticPorts => &mut net.net_output_kinetic_ports,
        OptionKey::NetKineticFilterCategory => &mut net.net_kinetic_filter_category,
        OptionKey::NetKineticFilterHexcode => &mut net.net_kinetic_filter_hexcode,
        OptionKey::NetAsterixOutPorts => &mut net.net_output_asterix_ports,
        OptionKey::NetAsterixInPorts => &mut net.net_input_asterix_ports,
        OptionKey::NetBeastReducePorts => &mut net.net_output_beast_reduce_ports,
        OptionKey::NetBindAddr => &mut net.net_bind_address,
        OptionKey::NetSbsPorts => &mut net.net_output_sbs_ports,
        OptionKey::NetSbsInPorts => &mut net.net_input_sbs_ports,
        OptionKey::NetJsonPorts => &mut net.net_output_json_ports,
        OptionKey::NetApiPorts => &mut net.net_output_api_ports,
        OptionKey::NetJaeroPorts => &mut net.net_output_jaero_ports,
        OptionKey::NetJaeroInPorts => &mut net.net_input_jaero_ports,
        OptionKey::NetVRSPorts => &mut net.net_output_vrs_ports,
        OptionKey::Garbage => &mut net.garbage_ports,
        _ => return None,
    })
}

/// The options that take no argument.
const fn flags(key: OptionKey, config: &mut Config) -> bool {
    match key {
        OptionKey::Net | OptionKey::NetOnly => config.net.net = true,
        OptionKey::NetKineticForwardMlat => config.net.forward_mlat_kinetic = true,
        OptionKey::NetAsterixReduce => config.net.asterix_reduce = true,
        OptionKey::NetBeastReduceOptimizeMlat => config.net.beast_reduce_optimize_mlat = true,
        OptionKey::NetSbsReduce => config.net.sbs_reduce = true,
        OptionKey::NetJsonPortNoPos => config.net.net_output_json_include_nopos = true,
        OptionKey::NetJsonPortWindTriggered => config.net.net_output_json_wind_triggered = true,
        OptionKey::Tar1090UseApi => config.net.tar1090_use_api = true,
        OptionKey::NetVerbatim => config.net.net_verbatim = true,
        OptionKey::NetReceiverId => {
            config.net.net_receiver_id = true;
            config.net.ping = true;
            config.net.tcp_buffers_auto = true;
        }
        OptionKey::NetIngest => config.net.net_ingest = true,
        _ => return false,
    }
    true
}

/// The options whose value is an integer or a size.
fn numbers(key: OptionKey, arg: &[u8], config: &mut Config) -> bool {
    match key {
        OptionKey::NetRoSize => config.net.net_output_flush_size = atoi(arg),
        OptionKey::NetBuffer => config.net.net_sndbuf_size = atoi(arg),
        // `atoi(arg) * 1024` is `int` arithmetic: signed overflow is undefined in C and wraps in
        // the reference build on both targets; the product is then stored as `uint32_t`.
        OptionKey::SdrBufSize => {
            config.device.sdr_buf_size = reinterpret_u32(atoi(arg).wrapping_mul(1024));
        }
        OptionKey::DecodeThreads => config.decode.decode_threads = atoi(arg).max(1),
        OptionKey::NetBeastReduceFilterAlt => {
            if atof(arg) > 0.0 {
                config.net.beast_reduce_filter_altitude = float_from_double(atof(arg));
            }
        }
        // `(float) atof(arg) * 1852.0f`: the cast binds first, so the multiply is single precision.
        OptionKey::NetBeastReduceFilterDist => {
            config.net.beast_reduce_filter_distance = float_from_double(atof(arg)) * 1852.0_f32;
        }
        _ => return false,
    }
    true
}

/// `(int64_t) (1000 * atof(arg))`.
fn thousand_times(arg: &[u8]) -> i64 {
    c_double_to_i64_trunc(1000.0 * atof(arg))
}

/// The options whose value is a number of seconds, kept as milliseconds.
fn intervals(key: OptionKey, arg: &[u8], config: &mut Config) -> bool {
    match key {
        OptionKey::NetHeartbeat => {
            config.net.net_heartbeat_interval = low_i32(thousand_times(arg));
        }
        OptionKey::NetRoInterval => {
            config.net.net_output_flush_interval = low_i32(thousand_times(arg));
        }
        OptionKey::NetRoIntervalBeastReduce => {
            config.net.net_output_flush_interval_beast_reduce = low_i32(thousand_times(arg));
        }
        OptionKey::NetBeastReduceInterval => beast_reduce_interval(arg, &mut config.net),
        OptionKey::NetJsonPortInterval => {
            config.net.net_output_json_interval = c_double_to_i64_trunc(atof(arg) * SECONDS);
        }
        OptionKey::ApiShutdownDelay => {
            config.api.api_shutdown_delay = c_double_to_i64_trunc(atof(arg) * SECONDS);
        }
        OptionKey::NetVRSInterval => {
            if atof(arg) > 0.0 {
                config.net.net_output_vrs_interval = c_double_to_i64_trunc(atof(arg) * SECONDS);
            }
        }
        OptionKey::NetConnectorDelay => config.net.net_connector_delay = thousand_times(arg),
        _ => return false,
    }
    true
}

/// `--net-beast-reduce-interval`: a negative or NaN value leaves the setting alone, and whatever
/// the setting holds afterwards is capped.
fn beast_reduce_interval(arg: &[u8], net: &mut NetConfig) {
    if atof(arg) >= 0.0 {
        net.net_output_beast_reduce_interval = low_i32(thousand_times(arg));
    }
    if net.net_output_beast_reduce_interval > BEAST_REDUCE_INTERVAL_MAX {
        net.net_output_beast_reduce_interval = BEAST_REDUCE_INTERVAL_MAX;
    }
}

#[cfg(test)]
mod tests {
    use super::{parse, string_field};
    use crate::config::Config;
    use crate::console::BufferConsole;
    use crate::host::HostLimits;
    use crate::key::OptionKey;
    use crate::personality::Personality;

    fn defaults() -> Config {
        Config::defaults(
            Personality::Readsb,
            &HostLimits::detect(),
            &mut BufferConsole::default(),
        )
    }

    #[test]
    fn a_key_that_is_not_a_network_setting_is_not_taken() {
        let mut config = defaults();
        assert!(!parse(OptionKey::NetConnector, b"x", &mut config));
        assert!(!parse(OptionKey::Lat, b"1", &mut config));
        assert_eq!(config, defaults());
    }

    #[test]
    fn only_the_api_port_forces_the_api_on() {
        let mut config = defaults();
        assert!(parse(OptionKey::NetApiPorts, b"0", &mut config));
        assert!(config.api.api);
        assert_eq!(config.net.net_output_api_ports, Some(b"0".to_vec()));
        let mut config = defaults();
        assert!(parse(OptionKey::NetBoPorts, b"1", &mut config));
        assert!(!config.api.api);
    }

    #[test]
    fn a_string_option_has_one_field() {
        let mut net = defaults().net;
        assert!(string_field(OptionKey::NetBoPorts, &mut net).is_some());
        assert!(string_field(OptionKey::Net, &mut net).is_none());
    }
}
