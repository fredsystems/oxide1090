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

//! The typed configuration: one [`Config`] of per-subsystem sections that mirror readsb's `struct _Modes`
//! and the file-static state of its SDR handlers.
//!
//! [`Config::defaults`] is `configSetDefaults` (`readsb.c:139-287`) together with `sdrInitConfig`:
//! `memset(&Modes, 0, ...)` first, then every explicit default, so a field that is not set explicitly
//! is zero, `None` (C `NULL`), or `false`.
//!
//! # Representation
//!
//! - Field names are readsb's C names in snake case, so the mapping to the C dump
//!   (`harness/config_dump.c`) is mechanical.
//! - C integer types are kept exactly: `int` is [`i32`], `int8_t` is [`i8`], `uint32_t` is [`u32`],
//!   `int64_t` is [`i64`], `uint64_t` is [`u64`], `double` is [`f64`], `float` is [`f32`], and
//!   `ssize_t` is [`i64`] (LP64).
//! - `char *` is `Option<Vec<u8>>`: `None` is `NULL`, and the bytes need not be UTF-8. The one fixed
//!   array, `uuid[48]`, is `[u8; 48]`.
//! - Fields C declares as an integer but only ever sets to 0 or 1 (every assignment in `readsb.c`,
//!   `sdr_beast.c`, and `sdr_ifile.c` was read) are `bool`. This is the parse boundary of an
//!   external format (the shared `state-representation` skill's config-toggle case); the tasks
//!   that consume the values convert them to domain enums at their own crate boundary. Fields that
//!   hold other values stay integers (`debug_lastStatus`, `onlyBin`, `trace_hist_only`,
//!   `dump_compressionLevel`, `gainStartup`, `json_location_accuracy`, and so on).
//! - `nfix_crc` is [`CrcFixMode`], `sdr_type` is [`SdrType`], and `ifile.input_format` is
//!   [`IfileFormat`]: each has C discriminants and `as_c()`.
//! - Sentinels are kept as C has them (`json_reliable == -13`, `preamble_threshold == 0`,
//!   `net_output_flush_interval_beast_reduce == -1`, a `None` port string versus `"0"`).
//!
//! # Where each field lives
//!
//! Sections are assigned by these rules, in order:
//!
//! 1. A field whose setting option is in the `Network options` group of `--help` is a
//!    [`NetConfig`] field. A field set by the Modes-S Beast, GNS HULC, or `ifile` options, or
//!    `sdr_type`, gain, or frequency, is a [`DeviceConfig`] field.
//! 2. `debug_*`, `verbose`, `*_focus`, fields only `--devel` sets, and `messageRateMult` are
//!    [`DebugConfig`] fields.
//! 3. `json_*`, `db_file`, `prom_file`, binCraft, and output-file knobs are [`JsonConfig`] fields;
//!    globe, heatmap, state, trace, and `acHashBits` knobs are [`GlobeConfig`] fields; `api*` are
//!    [`ApiConfig`] fields.
//! 4. Location, range, reliability, and persistence fields are [`ReceiverConfig`] fields.
//! 5. Everything else is a [`DecodeConfig`] field. The processor count and descriptor budget are
//!    [`HostConfig`] fields.
//!
//! A field with no setting option of its own, because `configAfterParse` derives it, is placed
//! with the fields it is derived from.
//!
//! | C name | Rust path | C type |
//! | --- | --- | --- |
//! | `num_procs` | `host.num_procs` | `int` |
//! | `sdr_buf_size` | `device.sdr_buf_size` | `uint32_t` |
//! | `sdr_buf_samples` | `device.sdr_buf_samples` | `uint32_t` |
//! | `currentTask` | `decode.current_task` | `char *` |
//! | `joinTimeout` | `decode.join_timeout` | `int64_t` |
//! | `dev_name` | `device.dev_name` | `char *` |
//! | `autoGain` | `device.auto_gain` | `int8_t` |
//! | `gainQuiet` | `device.gain_quiet` | `int8_t` |
//! | `gainStartup` | `device.gain_startup` | `int8_t` |
//! | `gainArg` | `device.gain_arg` | `char *` |
//! | `loudThreshold` | `device.loud_threshold` | `uint32_t` |
//! | `noiseLowThreshold` | `device.noise_low_threshold` | `uint32_t` |
//! | `noiseHighThreshold` | `device.noise_high_threshold` | `uint32_t` |
//! | `minGain` | `device.min_gain` | `int` |
//! | `gain` | `device.gain` | `int` |
//! | `dc_filter` | `device.dc_filter` | `int` |
//! | `sdr_type` | `device.sdr_type` | `sdr_type_t` |
//! | `freq` | `device.freq` | `int` |
//! | `decodeThreads` | `decode.decode_threads` | `int` |
//! | `max_fds` | `host.max_fds` | `int` |
//! | `max_fds_api` | `host.max_fds_api` | `int` |
//! | `max_fds_net` | `host.max_fds_net` | `int` |
//! | `state_chunk_size` | `globe.state_chunk_size` | `ssize_t` |
//! | `state_chunk_size_read` | `globe.state_chunk_size_read` | `ssize_t` |
//! | `acHashBits` | `globe.ac_hash_bits` | `int` |
//! | `acBuckets` | `globe.ac_buckets` | `int` |
//! | `receiver_table_hash_bits` | `decode.receiver_table_hash_bits` | `int` |
//! | `api` | `api.api` | `int8_t` |
//! | `apiThreadCount` | `api.api_thread_count` | `int` |
//! | `nfix_crc` | `decode.nfix_crc` | `int8_t` |
//! | `fixDF` | `decode.fix_df` | `int8_t` |
//! | `check_crc` | `decode.check_crc` | `int8_t` |
//! | `raw` | `decode.raw` | `int8_t` |
//! | `mode_ac` | `decode.mode_ac` | `int8_t` |
//! | `mode_ac_auto` | `decode.mode_ac_auto` | `int8_t` |
//! | `debug_net` | `debug.debug_net` | `int8_t` |
//! | `debug_serial` | `debug.debug_serial` | `int8_t` |
//! | `debug_flush` | `debug.debug_flush` | `int8_t` |
//! | `debug_no_discard` | `debug.debug_no_discard` | `int8_t` |
//! | `debug_nextra` | `debug.debug_nextra` | `int8_t` |
//! | `debug_cpr` | `debug.debug_cpr` | `int8_t` |
//! | `debug_speed_check` | `debug.debug_speed_check` | `int8_t` |
//! | `debug_garbage` | `debug.debug_garbage` | `int8_t` |
//! | `debug_receiver` | `debug.debug_receiver` | `int8_t` |
//! | `debug_rough_receiver_location` | `debug.debug_rough_receiver_location` | `int8_t` |
//! | `debug_traceCount` | `debug.debug_trace_count` | `int8_t` |
//! | `debug_traceAlloc` | `debug.debug_trace_alloc` | `int8_t` |
//! | `debug_sampleCounter` | `debug.debug_sample_counter` | `int8_t` |
//! | `debug_dbJson` | `debug.debug_db_json` | `int8_t` |
//! | `debug_ACAS` | `debug.debug_acas` | `int8_t` |
//! | `debug_api` | `debug.debug_api` | `int8_t` |
//! | `debug_recent` | `debug.debug_recent` | `int8_t` |
//! | `debug_squawk` | `debug.debug_squawk` | `int8_t` |
//! | `debug_ping` | `debug.debug_ping` | `int8_t` |
//! | `debug_callsign` | `debug.debug_callsign` | `int8_t` |
//! | `debug_nogps` | `debug.debug_nogps` | `int8_t` |
//! | `debug_uuid` | `debug.debug_uuid` | `int8_t` |
//! | `debug_bogus` | `debug.debug_bogus` | `int8_t` |
//! | `decode_all` | `decode.decode_all` | `int8_t` |
//! | `debug_maxRange` | `debug.debug_max_range` | `int8_t` |
//! | `debug_removeStaleDuration` | `debug.debug_remove_stale_duration` | `int8_t` |
//! | `debug_receiverRangeLimit` | `debug.debug_receiver_range_limit` | `int8_t` |
//! | `debug_yeet` | `debug.debug_yeet` | `int8_t` |
//! | `debug_7700` | `debug.debug_7700` | `int8_t` |
//! | `debug_send_uuid` | `debug.debug_send_uuid` | `int8_t` |
//! | `debug_provoke_segfault` | `debug.debug_provoke_segfault` | `int8_t` |
//! | `debug_position_timing` | `debug.debug_position_timing` | `int8_t` |
//! | `debug_lastStatus` | `debug.debug_last_status` | `int8_t` |
//! | `debug_gps` | `debug.debug_gps` | `int8_t` |
//! | `debug_planefinder` | `debug.debug_planefinder` | `int8_t` |
//! | `debug_zstd` | `debug.debug_zstd` | `int8_t` |
//! | `legacy_history` | `debug.legacy_history` | `int8_t` |
//! | `enable_zstd` | `debug.enable_zstd` | `int8_t` |
//! | `incrementId` | `debug.increment_id` | `int8_t` |
//! | `omitGlobeFiles` | `debug.omit_globe_files` | `int8_t` |
//! | `tar1090_no_globe` | `debug.tar1090_no_globe` | `int8_t` |
//! | `enableAcasCsv` | `debug.enable_acas_csv` | `int8_t` |
//! | `enableAcasJson` | `debug.enable_acas_json` | `int8_t` |
//! | `dump_accept_synthetic_now` | `debug.dump_accept_synthetic_now` | `int8_t` |
//! | `dump_ignore_synthetic_now` | `debug.dump_ignore_synthetic_now` | `int8_t` |
//! | `ifile_no_synthetic` | `debug.ifile_no_synthetic` | `int8_t` |
//! | `sbs_extra_fields` | `debug.sbs_extra_fields` | `int8_t` |
//! | `json_age_fields` | `debug.json_age_fields` | `int8_t` |
//! | `tar1090_use_api` | `net.tar1090_use_api` | `int8_t` |
//! | `verbose` | `debug.verbose` | `int8_t` |
//! | `net_verbatim` | `net.net_verbatim` | `int8_t` |
//! | `netReceiverId` | `net.net_receiver_id` | `int8_t` |
//! | `ping` | `net.ping` | `int8_t` |
//! | `netReceiverIdJson` | `json.net_receiver_id_json` | `int8_t` |
//! | `netIngest` | `net.net_ingest` | `int8_t` |
//! | `maxAircraft` | `globe.max_aircraft` | `int32_t` |
//! | `readProxy` | `debug.read_proxy` | `int8_t` |
//! | `enableClientsJson` | `debug.enable_clients_json` | `int8_t` |
//! | `forward_mlat` | `decode.forward_mlat` | `int8_t` |
//! | `forward_mlat_kinetic` | `net.forward_mlat_kinetic` | `int8_t` |
//! | `forward_mlat_sbs` | `decode.forward_mlat_sbs` | `int8_t` |
//! | `beast_forward_noforward` | `debug.beast_forward_noforward` | `int8_t` |
//! | `beast_set_noforward_timestamp` | `debug.beast_set_noforward_timestamp` | `int8_t` |
//! | `quiet` | `decode.quiet` | `int8_t` |
//! | `interactive` | `decode.interactive` | `int8_t` |
//! | `stats_range_histo` | `decode.stats_range_histo` | `int8_t` |
//! | `outline_json` | `json.outline_json` | `int8_t` |
//! | `onlyaddr` | `decode.onlyaddr` | `int8_t` |
//! | `metric` | `decode.metric` | `int8_t` |
//! | `use_gnss` | `decode.use_gnss` | `int8_t` |
//! | `mlat` | `decode.mlat` | `int8_t` |
//! | `json_location_accuracy` | `json.json_location_accuracy` | `int8_t` |
//! | `net` | `net.net` | `int8_t` |
//! | `net_only` | `net.net_only` | `int8_t` |
//! | `jsonLongtype` | `json.json_longtype` | `int8_t` |
//! | `viewadsb` | `decode.viewadsb` | `int8_t` |
//! | `sbsReduce` | `net.sbs_reduce` | `int8_t` |
//! | `asterixReduce` | `net.asterix_reduce` | `int8_t` |
//! | `beast_reduce_optimize_mlat` | `net.beast_reduce_optimize_mlat` | `int8_t` |
//! | `json_separate_ground` | `json.json_separate_ground` | `int8_t` |
//! | `ingestLimitRate` | `debug.ingest_limit_rate` | `int` |
//! | `ingestLimitPositionRate` | `debug.ingest_limit_position_rate` | `int` |
//! | `position_persistence` | `receiver.position_persistence` | `int` |
//! | `json_reliable` | `json.json_reliable` | `int` |
//! | `filterDF` | `decode.filter_df` | `uint32_t` |
//! | `filterDFbitset` | `decode.filter_df_bitset` | `uint32_t` |
//! | `trackExpireJaero` | `receiver.track_expire_jaero` | `int64_t` |
//! | `trackExpireMax` | `receiver.track_expire_max` | `int64_t` |
//! | `cpr_focus` | `debug.cpr_focus` | `uint32_t` |
//! | `trace_focus` | `debug.trace_focus` | `uint32_t` |
//! | `leg_focus` | `debug.leg_focus` | `uint32_t` |
//! | `show_only` | `decode.show_only` | `uint32_t` |
//! | `process_only` | `decode.process_only` | `uint32_t` |
//! | `receiver_focus` | `debug.receiver_focus` | `uint64_t` |
//! | `preambleThreshold` | `decode.preamble_threshold` | `uint32_t` |
//! | `net_forward_min_messages` | `debug.net_forward_min_messages` | `uint32_t` |
//! | `net_output_flush_size` | `net.net_output_flush_size` | `int` |
//! | `writerBufSize` | `net.writer_buf_size` | `int` |
//! | `net_output_beast_reduce_interval` | `net.net_output_beast_reduce_interval` | `int32_t` |
//! | `ping_reduce` | `debug.ping_reduce` | `int32_t` |
//! | `ping_reject` | `debug.ping_reject` | `int32_t` |
//! | `log_usb_jitter` | `debug.log_usb_jitter` | `int32_t` |
//! | `devel_log_ppm` | `debug.devel_log_ppm` | `int32_t` |
//! | `traceLastMax` | `debug.trace_last_max` | `int32_t` |
//! | `beforeLandHighRes` | `debug.before_land_high_res` | `int32_t` |
//! | `afterGroundTransitionHighRes` | `debug.after_ground_transition_high_res` | `int32_t` |
//! | `beast_reduce_filter_distance` | `net.beast_reduce_filter_distance` | `float` |
//! | `beast_reduce_filter_altitude` | `net.beast_reduce_filter_altitude` | `float` |
//! | `net_connector_delay` | `net.net_connector_delay` | `int64_t` |
//! | `net_heartbeat_interval` | `net.net_heartbeat_interval` | `int32_t` |
//! | `net_output_flush_interval` | `net.net_output_flush_interval` | `int32_t` |
//! | `net_output_flush_interval_beast_reduce` | `net.net_output_flush_interval_beast_reduce` | `int32_t` |
//! | `fUserLat` | `receiver.f_user_lat` | `double` |
//! | `fUserLon` | `receiver.f_user_lon` | `double` |
//! | `fUserAlt` | `receiver.f_user_alt` | `double` |
//! | `maxRange` | `receiver.max_range` | `double` |
//! | `latString` | `receiver.lat_string` | `char *` |
//! | `lonString` | `receiver.lon_string` | `char *` |
//! | `interactive_display_ttl` | `decode.interactive_display_ttl` | `int64_t` |
//! | `json_interval` | `json.json_interval` | `int64_t` |
//! | `stats_display_interval` | `decode.stats_display_interval` | `int64_t` |
//! | `range_outline_duration` | `json.range_outline_duration` | `int64_t` |
//! | `auto_exit` | `decode.auto_exit` | `int64_t` |
//! | `mlatForceDistance` | `debug.mlat_force_distance` | `double` |
//! | `mlatForceInterval` | `debug.mlat_force_interval` | `int64_t` |
//! | `db_file` | `json.db_file` | `char *` |
//! | `net_output_raw_ports` | `net.net_output_raw_ports` | `char *` |
//! | `net_input_raw_ports` | `net.net_input_raw_ports` | `char *` |
//! | `net_output_uat_replay_ports` | `net.net_output_uat_replay_ports` | `char *` |
//! | `net_input_uat_ports` | `net.net_input_uat_ports` | `char *` |
//! | `net_input_planefinder_ports` | `net.net_input_planefinder_ports` | `char *` |
//! | `net_output_sbs_ports` | `net.net_output_sbs_ports` | `char *` |
//! | `net_input_sbs_ports` | `net.net_input_sbs_ports` | `char *` |
//! | `net_output_jaero_ports` | `net.net_output_jaero_ports` | `char *` |
//! | `net_input_jaero_ports` | `net.net_input_jaero_ports` | `char *` |
//! | `net_input_beast_ports` | `net.net_input_beast_ports` | `char *` |
//! | `net_output_beast_ports` | `net.net_output_beast_ports` | `char *` |
//! | `net_output_kinetic_ports` | `net.net_output_kinetic_ports` | `char *` |
//! | `net_kinetic_filter_category` | `net.net_kinetic_filter_category` | `char *` |
//! | `net_kinetic_filter_hexcode` | `net.net_kinetic_filter_hexcode` | `char *` |
//! | `net_output_beast_reduce_ports` | `net.net_output_beast_reduce_ports` | `char *` |
//! | `net_output_asterix_ports` | `net.net_output_asterix_ports` | `char *` |
//! | `net_input_asterix_ports` | `net.net_input_asterix_ports` | `char *` |
//! | `net_output_json_ports` | `net.net_output_json_ports` | `char *` |
//! | `net_output_api_ports` | `net.net_output_api_ports` | `char *` |
//! | `garbage_ports` | `net.garbage_ports` | `char *` |
//! | `net_output_vrs_ports` | `net.net_output_vrs_ports` | `char *` |
//! | `net_output_vrs_interval` | `net.net_output_vrs_interval` | `int64_t` |
//! | `net_output_json_interval` | `net.net_output_json_interval` | `int64_t` |
//! | `net_connectors` (with `net_connectors_count`) | `net.net_connectors` | `struct net_connector *` |
//! | `uuid` | `net.uuid` | `char[48]` |
//! | `net_bind_address` | `net.net_bind_address` | `char *` |
//! | `json_dir` | `json.json_dir` | `char *` |
//! | `globe_history_dir` | `globe.globe_history_dir` | `char *` |
//! | `fullTraceDir` | `globe.full_trace_dir` | `char *` |
//! | `state_parent_dir` | `globe.state_parent_dir` | `char *` |
//! | `dump_beast_dir` | `json.dump_beast_dir` | `char *` |
//! | `dump_interval` | `json.dump_interval` | `int32_t` |
//! | `dump_compressionLevel` | `json.dump_compression_level` | `int8_t` |
//! | `beast_dated_dirs` | `debug.beast_dated_dirs` | `int8_t` |
//! | `net_output_json_include_nopos` | `net.net_output_json_include_nopos` | `int8_t` |
//! | `net_output_json_wind_triggered` | `net.net_output_json_wind_triggered` | `int8_t` |
//! | `writeTraces` | `globe.write_traces` | `int8_t` |
//! | `dump_reduce` | `debug.dump_reduce` | `int8_t` |
//! | `state_only_on_exit` | `globe.state_only_on_exit` | `int8_t` |
//! | `state_write_interval` | `globe.state_write_interval` | `int64_t` |
//! | `prom_file` | `json.prom_file` | `char *` |
//! | `heatmap_current_interval` | `globe.heatmap_current_interval` | `int64_t` |
//! | `heatmap_interval` | `globe.heatmap_interval` | `int64_t` |
//! | `heatmap` | `globe.heatmap` | `int` |
//! | `heatmap_dir` | `globe.heatmap_dir` | `char *` |
//! | `keep_traces` | `globe.keep_traces` | `int64_t` |
//! | `json_trace_interval` | `json.json_trace_interval` | `int64_t` |
//! | `traceMax` | `globe.trace_max` | `int32_t` |
//! | `traceReserve` | `globe.trace_reserve` | `int32_t` |
//! | `traceRecentPoints` | `globe.trace_recent_points` | `int32_t` |
//! | `traceCachePoints` | `globe.trace_cache_points` | `int32_t` |
//! | `traceChunkPoints` | `globe.trace_chunk_points` | `int32_t` |
//! | `traceChunkMaxBytes` | `globe.trace_chunk_max_bytes` | `int32_t` |
//! | `json_globe_index` | `json.json_globe_index` | `int` |
//! | `acasFD1` | `json.acas_fd1` | `int` |
//! | `acasFD2` | `json.acas_fd2` | `int` |
//! | `json_gzip` | `json.json_gzip` | `int` |
//! | `beast_baudrate` | `device.beast_baudrate` | `int` |
//! | `beast_serial` | `device.beast_serial` | `char *` |
//! | `net_sndbuf_size` | `net.net_sndbuf_size` | `int` |
//! | `netBufSize` | `net.net_buf_size` | `int` |
//! | `trace_hist_only` | `globe.trace_hist_only` | `int` |
//! | `sbsOverrideSquawk` | `debug.sbs_override_squawk` | `int` |
//! | `messageRateMult` | `debug.message_rate_mult` | `float` |
//! | `binCraftVersion` | `json.bin_craft_version` | `uint32_t` |
//! | `userLocationValid` | `receiver.user_location_valid` | `int8_t` |
//! | `userLocationRef` | `receiver.user_location_ref` | `int8_t` |
//! | `biastee` | `device.biastee` | `int8_t` |
//! | `onlyBin` | `json.only_bin` | `int8_t` |
//! | `enableBinGz` | `json.enable_bin_gz` | `int8_t` |
//! | `tcpBuffersAuto` | `net.tcp_buffers_auto` | `int8_t` |
//! | `apiShutdownDelay` | `api.api_shutdown_delay` | `int64_t` |
//! | `ifile.filename`, `ifile.input_format`, `ifile.throttle` | `device.ifile.*` | `const char *`, `input_format_t`, `bool` |
//! | `BeastSettings.*` (6 members) | `device.beast.*` | `bool` |
//!
//! # Placement decisions
//!
//! Rule order decides where two rules could claim a field; a few of those calls are worth stating.
//!
//! - `api`, `api_thread_count`, and `api_shutdown_delay` are [`ApiConfig`] by rule 3's `api*`:
//!   read strictly, rule 1 (the options are in the `Network options` group) and rule 2 (`--devel`)
//!   would leave [`ApiConfig`] empty.
//! - `json_location_accuracy`, `json_reliable`, `json_trace_interval`, and `json_globe_index`
//!   are [`JsonConfig`] by the `json_*` prefix of rule 3, ahead of rule 4's location and
//!   reliability and rule 3's own globe and trace clause.
//! - `sdr_buf_size`, `sdr_buf_samples` (derived from it), and `decode_threads` are orchestrator
//!   overrides of rule 1: their options are in the `Network options` group, but `sdr_buf_size` and
//!   `sdr_buf_samples` are SDR input settings ([`DeviceConfig`]) and `decode_threads` is a decoding
//!   setting ([`DecodeConfig`]). `uuid` stays a [`NetConfig`] field by rule 1.
//! - `forward_mlat` and `forward_mlat_sbs` are [`DecodeConfig`]: their options are in the
//!   `General options` group, and no other rule claims them.
//! - `mode_ac` and `mode_ac_auto` are [`DecodeConfig`], their primary options being `--modeac` and
//!   `--modeac-auto`; the Beast option `--beast-modeac` also sets them.
//! - `dev_name`, `dc_filter`, and `biastee` are [`DeviceConfig`]: SDR input settings alongside
//!   `freq` and gain.
//! - `net_receiver_id_json`, `outline_json`, `range_outline_duration`, `acas_fd1`, `acas_fd2`,
//!   `dump_beast_dir`, `dump_interval`, and `dump_compression_level` are [`JsonConfig`]: output
//!   file knobs (rule 3).
//! - `track_expire_jaero` and `track_expire_max` are [`ReceiverConfig`] (persistence, rule 4).
//! - `full_trace_dir` and `trace_hist_only` are [`GlobeConfig`] (trace, rule 3).

mod api;
mod debug;
mod decode;
mod device;
mod globe;
mod host;
mod json;
mod net;
mod receiver;

pub use api::ApiConfig;
pub use debug::DebugConfig;
pub use decode::{CrcFixMode, DecodeConfig};
pub use device::{BeastConfig, DeviceConfig, IfileConfig, IfileFormat, SdrType};
pub use globe::GlobeConfig;
pub use host::HostConfig;
pub use json::JsonConfig;
pub use net::{NetConfig, NetConnector};
pub use receiver::ReceiverConfig;

use crate::console::Console;
use crate::host::HostLimits;
use crate::personality::Personality;

/// readsb's whole configuration, as `configSetDefaults` leaves it and the command line then changes it.
///
/// See the documentation of the `config` module for what each section holds and where every C field lives.
#[derive(Debug, Clone, PartialEq)]
pub struct Config {
    /// Which program readsb runs as; chosen from `argv[0]`.
    pub personality: Personality,
    /// Decoding and display settings.
    pub decode: DecodeConfig,
    /// Receiver location and tracking settings.
    pub receiver: ReceiverConfig,
    /// Networking settings.
    pub net: NetConfig,
    /// File output settings.
    pub json: JsonConfig,
    /// Globe, heatmap, state, and trace settings.
    pub globe: GlobeConfig,
    /// Data-source settings, including the `ifile` and Beast handlers' state.
    pub device: DeviceConfig,
    /// HTTP API settings.
    pub api: ApiConfig,
    /// Debugging and development settings.
    pub debug: DebugConfig,
    /// Values read from the host.
    pub host: HostConfig,
}

impl Config {
    /// `configSetDefaults` and `sdrInitConfig`: the configuration before any option is parsed.
    ///
    /// `personality` is stored as given: readsb decides it in `parseCommandLine`, after the defaults
    /// are set, so it changes no default. `host` supplies the soft `RLIMIT_NOFILE` limit for
    /// `max_fds`; if that limit is unusable, C's `WARNING:` lines are written to `console`.
    #[must_use]
    pub fn defaults(
        personality: Personality,
        host: &HostLimits,
        console: &mut dyn Console,
    ) -> Self {
        Self {
            personality,
            decode: DecodeConfig::defaults(),
            receiver: ReceiverConfig::defaults(),
            net: NetConfig::defaults(),
            json: JsonConfig::defaults(),
            globe: GlobeConfig::defaults(),
            device: DeviceConfig::defaults(),
            api: ApiConfig::defaults(),
            debug: DebugConfig::defaults(),
            host: HostConfig::defaults(host, console),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Config, CrcFixMode, IfileFormat, SdrType};
    use crate::console::BufferConsole;
    use crate::host::{HostLimits, RlimitNofile};
    use crate::personality::Personality;

    fn defaults(personality: Personality) -> Config {
        let limits = HostLimits {
            num_procs: 4,
            rlimit_nofile: RlimitNofile::Limit(1024),
        };
        Config::defaults(personality, &limits, &mut BufferConsole::default())
    }

    #[test]
    fn personality_is_stored_and_changes_no_default() {
        let readsb = defaults(Personality::Readsb);
        let viewadsb = defaults(Personality::Viewadsb);
        assert_eq!(readsb.personality, Personality::Readsb);
        assert_eq!(viewadsb.personality, Personality::Viewadsb);
        let mut renamed = viewadsb;
        renamed.personality = Personality::Readsb;
        assert_eq!(readsb, renamed);
    }

    #[test]
    fn sentinels_are_kept_as_c_has_them() {
        let config = defaults(Personality::Readsb);
        assert_eq!(config.json.json_reliable, -13);
        assert_eq!(config.decode.preamble_threshold, 0);
        assert_eq!(config.net.net_output_flush_interval_beast_reduce, -1);
        assert_eq!(config.net.net_output_raw_ports.as_deref(), Some(&b"0"[..]));
        assert_eq!(config.net.net_output_asterix_ports, None);
        assert_eq!(config.net.garbage_ports, None);
        assert_eq!(config.decode.show_only, 0xff12_3456);
    }

    #[test]
    fn explicit_defaults_match_configsetdefaults() {
        let config = defaults(Personality::Readsb);
        assert_eq!(config.decode.nfix_crc, CrcFixMode::OneBit);
        assert_eq!(config.device.sdr_type, SdrType::None);
        assert_eq!(config.device.gain, 999_999);
        assert_eq!(config.device.freq, 1_090_000_000);
        assert_eq!(
            config.device.beast_serial.as_deref(),
            Some(&b"/dev/ttyUSB0"[..])
        );
        assert_eq!(config.device.ifile.input_format, IfileFormat::Uc8);
        assert!(config.device.beast.mlat_timestamp);
        assert!(config.device.beast.fec);
        assert!(config.device.beast.crc);
        assert!(!config.device.beast.filter_df045);
        assert_eq!(config.receiver.max_range.to_bits(), 833_400.0_f64.to_bits());
        assert_eq!(config.receiver.f_user_alt.to_bits(), (-2.0e6_f64).to_bits());
        assert_eq!(config.globe.ac_buckets, 1 << config.globe.ac_hash_bits);
        assert_eq!(
            config.globe.state_chunk_size,
            config.globe.state_chunk_size_read
        );
        assert_eq!(config.host.max_fds, 992);
        assert_eq!(config.host.num_procs, 0);
        assert_eq!(config.net.net_connectors, Vec::new());
        assert_eq!(config.net.uuid, [0; 48]);
    }

    #[test]
    fn enum_c_values_follow_the_c_declarations() {
        let sdr = [
            (SdrType::None, 0),
            (SdrType::Ifile, 1),
            (SdrType::RtlSdr, 2),
            (SdrType::BladeRf, 3),
            (SdrType::MicroBladeRf, 4),
            (SdrType::HackRf, 5),
            (SdrType::ModesBeast, 6),
            (SdrType::PlutoSdr, 7),
            (SdrType::SoapySdr, 8),
            (SdrType::Gns, 9),
        ];
        for (kind, value) in sdr {
            assert_eq!(kind.as_c(), value);
        }
        assert_eq!(IfileFormat::Uc8.as_c(), 0);
        assert_eq!(IfileFormat::Sc16.as_c(), 1);
        assert_eq!(IfileFormat::Sc16Q11.as_c(), 2);
        assert_eq!(CrcFixMode::Off.as_c(), 0);
        assert_eq!(CrcFixMode::OneBit.as_c(), 1);
        assert_eq!(CrcFixMode::TwoBit.as_c(), 2);
    }
}
