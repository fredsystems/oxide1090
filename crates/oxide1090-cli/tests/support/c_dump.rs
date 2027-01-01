// Copyright (C) 2026 Fred Clausen
// SPDX-License-Identifier: GPL-3.0-or-later

//! `render_c_dump`: renders a [`Config`] as `harness/config_dump.c` prints its fields.
//!
//! One `name=value` line per field, in `harness/config_fields.inc` order, then `ifile.*`, then
//! `BeastSettings.*`. Integers are decimal; `double` and `float` (promoted to `double`) are `%a`;
//! `char *` is `"..."` with every byte outside 0x20-0x7e, and `"` and `\`, written as `\xHH`, or
//! `(null)`; `uuid` is 96 lowercase hex digits.

use std::fmt::Write as _;

use oxide1090_cli::{Config, NetConnector};

struct Dump {
    text: Vec<u8>,
}

impl Dump {
    fn line(&mut self, name: &str, value: &str) {
        self.text.extend_from_slice(name.as_bytes());
        self.text.push(b'=');
        self.text.extend_from_slice(value.as_bytes());
        self.text.push(b'\n');
    }

    fn int(&mut self, name: &str, value: impl Into<i64>) {
        self.line(name, &value.into().to_string());
    }

    fn uint(&mut self, name: &str, value: impl Into<u64>) {
        self.line(name, &value.into().to_string());
    }

    fn flag(&mut self, name: &str, value: bool) {
        self.line(name, if value { "1" } else { "0" });
    }

    fn float(&mut self, name: &str, value: impl Into<f64>) {
        self.line(name, &format_a(value.into()));
    }

    fn string(&mut self, name: &str, value: Option<&[u8]>) {
        let Some(bytes) = value else {
            self.line(name, "(null)");
            return;
        };
        self.text.extend_from_slice(name.as_bytes());
        self.text.extend_from_slice(b"=\"");
        for &byte in bytes {
            if (0x20..=0x7e).contains(&byte) && byte != b'"' && byte != b'\\' {
                self.text.push(byte);
            } else {
                self.text
                    .extend_from_slice(format!("\\x{byte:02x}").as_bytes());
            }
        }
        self.text.extend_from_slice(b"\"\n");
    }

    fn hex(&mut self, name: &str, bytes: &[u8]) {
        let mut text = String::with_capacity(bytes.len() * 2);
        for byte in bytes {
            // Writing to a String cannot fail.
            let _ = write!(text, "{byte:02x}");
        }
        self.line(name, &text);
    }

    fn connectors(&mut self, connectors: &[NetConnector]) {
        self.int(
            "net_connectors_count",
            i64::try_from(connectors.len()).unwrap_or(i64::MAX),
        );
        for (index, connector) in connectors.iter().enumerate() {
            let strings: [(&str, &Option<Vec<u8>>); 9] = [
                ("connect_string", &connector.connect_string),
                ("address", &connector.address),
                ("address0", &connector.address0),
                ("address1", &connector.address1),
                ("port", &connector.port),
                ("port0", &connector.port0),
                ("port1", &connector.port1),
                ("protocol", &connector.protocol),
                ("uuid", &connector.uuid),
            ];
            for (member, value) in strings {
                self.string(
                    &format!("net_connectors[{index}].{member}"),
                    value.as_deref(),
                );
            }
            self.flag(
                &format!("net_connectors[{index}].silent_fail"),
                connector.silent_fail,
            );
        }
    }
}

/// `value` as C's `printf("%a")` writes it.
pub(crate) fn format_a(value: f64) -> String {
    let bits = value.to_bits();
    let sign = if bits >> 63 == 1 { "-" } else { "" };
    let exponent_field = (bits >> 52) & 0x7ff;
    let fraction = bits & ((1 << 52) - 1);
    if exponent_field == 0x7ff {
        return format!("{sign}{}", if fraction == 0 { "inf" } else { "nan" });
    }
    if exponent_field == 0 && fraction == 0 {
        return format!("{sign}0x0p+0");
    }
    let (lead, exponent) = if exponent_field == 0 {
        (0, -1022)
    } else {
        (1, i64::try_from(exponent_field).unwrap_or(0) - 1023)
    };
    let fraction_text = format!("{fraction:013x}");
    let fraction_text = fraction_text.trim_end_matches('0');
    let point = if fraction_text.is_empty() { "" } else { "." };
    format!("{sign}0x{lead}{point}{fraction_text}p{exponent:+}")
}

/// Part 1 of 9 of the dump: consecutive entries of `config_fields.inc` (then the `ifile` and
/// `BeastSettings` members, last).
fn dump_part_1(d: &mut Dump, config: &Config) {
    d.int("num_procs", config.host.num_procs);
    d.uint("sdr_buf_size", config.device.sdr_buf_size);
    d.uint("sdr_buf_samples", config.device.sdr_buf_samples);
    d.string("currentTask", config.decode.current_task.as_deref());
    d.int("joinTimeout", config.decode.join_timeout);
    d.string("dev_name", config.device.dev_name.as_deref());
    d.flag("autoGain", config.device.auto_gain);
    d.flag("gainQuiet", config.device.gain_quiet);
    d.int("gainStartup", config.device.gain_startup);
    d.string("gainArg", config.device.gain_arg.as_deref());
    d.uint("loudThreshold", config.device.loud_threshold);
    d.uint("noiseLowThreshold", config.device.noise_low_threshold);
    d.uint("noiseHighThreshold", config.device.noise_high_threshold);
    d.int("minGain", config.device.min_gain);
    d.int("gain", config.device.gain);
    d.flag("dc_filter", config.device.dc_filter);
    d.int("sdr_type", config.device.sdr_type.as_c());
    d.int("freq", config.device.freq);
    d.int("decodeThreads", config.decode.decode_threads);
    d.int("max_fds", config.host.max_fds);
    d.int("max_fds_api", config.host.max_fds_api);
    d.int("max_fds_net", config.host.max_fds_net);
    d.int("state_chunk_size", config.globe.state_chunk_size);
    d.int("state_chunk_size_read", config.globe.state_chunk_size_read);
    d.int("acHashBits", config.globe.ac_hash_bits);
    d.int("acBuckets", config.globe.ac_buckets);
    d.int(
        "receiver_table_hash_bits",
        config.decode.receiver_table_hash_bits,
    );
    d.flag("api", config.api.api);
}

/// Part 2 of 9 of the dump: consecutive entries of `config_fields.inc` (then the `ifile` and
/// `BeastSettings` members, last).
fn dump_part_2(d: &mut Dump, config: &Config) {
    d.int("apiThreadCount", config.api.api_thread_count);
    d.int("nfix_crc", config.decode.nfix_crc.as_c());
    d.flag("fixDF", config.decode.fix_df);
    d.flag("check_crc", config.decode.check_crc);
    d.flag("raw", config.decode.raw);
    d.flag("mode_ac", config.decode.mode_ac);
    d.flag("mode_ac_auto", config.decode.mode_ac_auto);
    d.flag("debug_net", config.debug.debug_net);
    d.flag("debug_serial", config.debug.debug_serial);
    d.flag("debug_flush", config.debug.debug_flush);
    d.flag("debug_no_discard", config.debug.debug_no_discard);
    d.flag("debug_nextra", config.debug.debug_nextra);
    d.flag("debug_cpr", config.debug.debug_cpr);
    d.flag("debug_speed_check", config.debug.debug_speed_check);
    d.flag("debug_garbage", config.debug.debug_garbage);
    d.flag("debug_receiver", config.debug.debug_receiver);
    d.flag(
        "debug_rough_receiver_location",
        config.debug.debug_rough_receiver_location,
    );
    d.flag("debug_traceCount", config.debug.debug_trace_count);
    d.flag("debug_traceAlloc", config.debug.debug_trace_alloc);
    d.flag("debug_sampleCounter", config.debug.debug_sample_counter);
    d.flag("debug_dbJson", config.debug.debug_db_json);
    d.flag("debug_ACAS", config.debug.debug_acas);
    d.flag("debug_api", config.debug.debug_api);
    d.flag("debug_recent", config.debug.debug_recent);
    d.flag("debug_squawk", config.debug.debug_squawk);
    d.flag("debug_ping", config.debug.debug_ping);
    d.flag("debug_callsign", config.debug.debug_callsign);
    d.flag("debug_nogps", config.debug.debug_nogps);
}

/// Part 3 of 9 of the dump: consecutive entries of `config_fields.inc` (then the `ifile` and
/// `BeastSettings` members, last).
fn dump_part_3(d: &mut Dump, config: &Config) {
    d.flag("debug_uuid", config.debug.debug_uuid);
    d.flag("debug_bogus", config.debug.debug_bogus);
    d.flag("decode_all", config.decode.decode_all);
    d.flag("debug_maxRange", config.debug.debug_max_range);
    d.flag(
        "debug_removeStaleDuration",
        config.debug.debug_remove_stale_duration,
    );
    d.flag(
        "debug_receiverRangeLimit",
        config.debug.debug_receiver_range_limit,
    );
    d.flag("debug_yeet", config.debug.debug_yeet);
    d.flag("debug_7700", config.debug.debug_7700);
    d.flag("debug_send_uuid", config.debug.debug_send_uuid);
    d.flag(
        "debug_provoke_segfault",
        config.debug.debug_provoke_segfault,
    );
    d.flag("debug_position_timing", config.debug.debug_position_timing);
    d.int("debug_lastStatus", config.debug.debug_last_status);
    d.flag("debug_gps", config.debug.debug_gps);
    d.flag("debug_planefinder", config.debug.debug_planefinder);
    d.flag("debug_zstd", config.debug.debug_zstd);
    d.flag("legacy_history", config.debug.legacy_history);
    d.flag("enable_zstd", config.debug.enable_zstd);
    d.flag("incrementId", config.debug.increment_id);
    d.flag("omitGlobeFiles", config.debug.omit_globe_files);
    d.flag("tar1090_no_globe", config.debug.tar1090_no_globe);
    d.flag("enableAcasCsv", config.debug.enable_acas_csv);
    d.flag("enableAcasJson", config.debug.enable_acas_json);
    d.flag(
        "dump_accept_synthetic_now",
        config.debug.dump_accept_synthetic_now,
    );
    d.flag(
        "dump_ignore_synthetic_now",
        config.debug.dump_ignore_synthetic_now,
    );
    d.flag("ifile_no_synthetic", config.debug.ifile_no_synthetic);
    d.flag("sbs_extra_fields", config.debug.sbs_extra_fields);
    d.flag("json_age_fields", config.debug.json_age_fields);
    d.flag("tar1090_use_api", config.net.tar1090_use_api);
}

/// Part 4 of 9 of the dump: consecutive entries of `config_fields.inc` (then the `ifile` and
/// `BeastSettings` members, last).
fn dump_part_4(d: &mut Dump, config: &Config) {
    d.flag("verbose", config.debug.verbose);
    d.flag("net_verbatim", config.net.net_verbatim);
    d.flag("netReceiverId", config.net.net_receiver_id);
    d.flag("ping", config.net.ping);
    d.flag("netReceiverIdJson", config.json.net_receiver_id_json);
    d.flag("netIngest", config.net.net_ingest);
    d.int("maxAircraft", config.globe.max_aircraft);
    d.flag("readProxy", config.debug.read_proxy);
    d.flag("enableClientsJson", config.debug.enable_clients_json);
    d.flag("forward_mlat", config.decode.forward_mlat);
    d.flag("forward_mlat_kinetic", config.net.forward_mlat_kinetic);
    d.flag("forward_mlat_sbs", config.decode.forward_mlat_sbs);
    d.flag(
        "beast_forward_noforward",
        config.debug.beast_forward_noforward,
    );
    d.flag(
        "beast_set_noforward_timestamp",
        config.debug.beast_set_noforward_timestamp,
    );
    d.flag("quiet", config.decode.quiet);
    d.flag("interactive", config.decode.interactive);
    d.flag("stats_range_histo", config.decode.stats_range_histo);
    d.flag("outline_json", config.json.outline_json);
    d.flag("onlyaddr", config.decode.onlyaddr);
    d.flag("metric", config.decode.metric);
    d.flag("use_gnss", config.decode.use_gnss);
    d.flag("mlat", config.decode.mlat);
    d.int("json_location_accuracy", config.json.json_location_accuracy);
    d.flag("net", config.net.net);
    d.flag("net_only", config.net.net_only);
    d.flag("jsonLongtype", config.json.json_longtype);
    d.flag("viewadsb", config.decode.viewadsb);
    d.flag("sbsReduce", config.net.sbs_reduce);
    d.flag("asterixReduce", config.net.asterix_reduce);
}

/// Part 5 of 9 of the dump: consecutive entries of `config_fields.inc` (then the `ifile` and
/// `BeastSettings` members, last).
fn dump_part_5(d: &mut Dump, config: &Config) {
    d.flag(
        "beast_reduce_optimize_mlat",
        config.net.beast_reduce_optimize_mlat,
    );
    d.flag("json_separate_ground", config.json.json_separate_ground);
    d.int("ingestLimitRate", config.debug.ingest_limit_rate);
    d.int(
        "ingestLimitPositionRate",
        config.debug.ingest_limit_position_rate,
    );
    d.int("position_persistence", config.receiver.position_persistence);
    d.int("json_reliable", config.json.json_reliable);
    d.uint("filterDF", config.decode.filter_df);
    d.uint("filterDFbitset", config.decode.filter_df_bitset);
    d.int("trackExpireJaero", config.receiver.track_expire_jaero);
    d.int("trackExpireMax", config.receiver.track_expire_max);
    d.uint("cpr_focus", config.debug.cpr_focus);
    d.uint("trace_focus", config.debug.trace_focus);
    d.uint("leg_focus", config.debug.leg_focus);
    d.uint("show_only", config.decode.show_only);
    d.uint("process_only", config.decode.process_only);
    d.uint("receiver_focus", config.debug.receiver_focus);
    d.uint("preambleThreshold", config.decode.preamble_threshold);
    d.uint(
        "net_forward_min_messages",
        config.debug.net_forward_min_messages,
    );
    d.int("net_output_flush_size", config.net.net_output_flush_size);
    d.int("writerBufSize", config.net.writer_buf_size);
    d.int(
        "net_output_beast_reduce_interval",
        config.net.net_output_beast_reduce_interval,
    );
    d.int("ping_reduce", config.debug.ping_reduce);
    d.int("ping_reject", config.debug.ping_reject);
    d.int("log_usb_jitter", config.debug.log_usb_jitter);
    d.int("devel_log_ppm", config.debug.devel_log_ppm);
    d.int("traceLastMax", config.debug.trace_last_max);
    d.int("beforeLandHighRes", config.debug.before_land_high_res);
    d.int(
        "afterGroundTransitionHighRes",
        config.debug.after_ground_transition_high_res,
    );
}

/// Part 6 of 9 of the dump: consecutive entries of `config_fields.inc` (then the `ifile` and
/// `BeastSettings` members, last).
fn dump_part_6(d: &mut Dump, config: &Config) {
    d.float(
        "beast_reduce_filter_distance",
        config.net.beast_reduce_filter_distance,
    );
    d.float(
        "beast_reduce_filter_altitude",
        config.net.beast_reduce_filter_altitude,
    );
    d.int("net_connector_delay", config.net.net_connector_delay);
    d.int("net_heartbeat_interval", config.net.net_heartbeat_interval);
    d.int(
        "net_output_flush_interval",
        config.net.net_output_flush_interval,
    );
    d.int(
        "net_output_flush_interval_beast_reduce",
        config.net.net_output_flush_interval_beast_reduce,
    );
    d.float("fUserLat", config.receiver.f_user_lat);
    d.float("fUserLon", config.receiver.f_user_lon);
    d.float("fUserAlt", config.receiver.f_user_alt);
    d.float("maxRange", config.receiver.max_range);
    d.string("latString", config.receiver.lat_string.as_deref());
    d.string("lonString", config.receiver.lon_string.as_deref());
    d.int(
        "interactive_display_ttl",
        config.decode.interactive_display_ttl,
    );
    d.int("json_interval", config.json.json_interval);
    d.int(
        "stats_display_interval",
        config.decode.stats_display_interval,
    );
    d.int("range_outline_duration", config.json.range_outline_duration);
    d.int("auto_exit", config.decode.auto_exit);
    d.float("mlatForceDistance", config.debug.mlat_force_distance);
    d.int("mlatForceInterval", config.debug.mlat_force_interval);
    d.string("db_file", config.json.db_file.as_deref());
    d.string(
        "net_output_raw_ports",
        config.net.net_output_raw_ports.as_deref(),
    );
    d.string(
        "net_input_raw_ports",
        config.net.net_input_raw_ports.as_deref(),
    );
    d.string(
        "net_output_uat_replay_ports",
        config.net.net_output_uat_replay_ports.as_deref(),
    );
    d.string(
        "net_input_uat_ports",
        config.net.net_input_uat_ports.as_deref(),
    );
    d.string(
        "net_input_planefinder_ports",
        config.net.net_input_planefinder_ports.as_deref(),
    );
    d.string(
        "net_output_sbs_ports",
        config.net.net_output_sbs_ports.as_deref(),
    );
    d.string(
        "net_input_sbs_ports",
        config.net.net_input_sbs_ports.as_deref(),
    );
    d.string(
        "net_output_jaero_ports",
        config.net.net_output_jaero_ports.as_deref(),
    );
}

/// Part 7 of 9 of the dump: consecutive entries of `config_fields.inc` (then the `ifile` and
/// `BeastSettings` members, last).
fn dump_part_7(d: &mut Dump, config: &Config) {
    d.string(
        "net_input_jaero_ports",
        config.net.net_input_jaero_ports.as_deref(),
    );
    d.string(
        "net_input_beast_ports",
        config.net.net_input_beast_ports.as_deref(),
    );
    d.string(
        "net_output_beast_ports",
        config.net.net_output_beast_ports.as_deref(),
    );
    d.string(
        "net_output_kinetic_ports",
        config.net.net_output_kinetic_ports.as_deref(),
    );
    d.string(
        "net_kinetic_filter_category",
        config.net.net_kinetic_filter_category.as_deref(),
    );
    d.string(
        "net_kinetic_filter_hexcode",
        config.net.net_kinetic_filter_hexcode.as_deref(),
    );
    d.string(
        "net_output_beast_reduce_ports",
        config.net.net_output_beast_reduce_ports.as_deref(),
    );
    d.string(
        "net_output_asterix_ports",
        config.net.net_output_asterix_ports.as_deref(),
    );
    d.string(
        "net_input_asterix_ports",
        config.net.net_input_asterix_ports.as_deref(),
    );
    d.string(
        "net_output_json_ports",
        config.net.net_output_json_ports.as_deref(),
    );
    d.string(
        "net_output_api_ports",
        config.net.net_output_api_ports.as_deref(),
    );
    d.string("garbage_ports", config.net.garbage_ports.as_deref());
    d.string(
        "net_output_vrs_ports",
        config.net.net_output_vrs_ports.as_deref(),
    );
    d.int(
        "net_output_vrs_interval",
        config.net.net_output_vrs_interval,
    );
    d.int(
        "net_output_json_interval",
        config.net.net_output_json_interval,
    );
    d.connectors(&config.net.net_connectors);
    d.hex("uuid", &config.net.uuid);
    d.string("net_bind_address", config.net.net_bind_address.as_deref());
    d.string("json_dir", config.json.json_dir.as_deref());
    d.string(
        "globe_history_dir",
        config.globe.globe_history_dir.as_deref(),
    );
    d.string("fullTraceDir", config.globe.full_trace_dir.as_deref());
    d.string("state_parent_dir", config.globe.state_parent_dir.as_deref());
    d.string("dump_beast_dir", config.json.dump_beast_dir.as_deref());
    d.int("dump_interval", config.json.dump_interval);
    d.int("dump_compressionLevel", config.json.dump_compression_level);
    d.flag("beast_dated_dirs", config.debug.beast_dated_dirs);
    d.flag(
        "net_output_json_include_nopos",
        config.net.net_output_json_include_nopos,
    );
    d.flag(
        "net_output_json_wind_triggered",
        config.net.net_output_json_wind_triggered,
    );
}

/// Part 8 of 9 of the dump: consecutive entries of `config_fields.inc` (then the `ifile` and
/// `BeastSettings` members, last).
fn dump_part_8(d: &mut Dump, config: &Config) {
    d.flag("writeTraces", config.globe.write_traces);
    d.flag("dump_reduce", config.debug.dump_reduce);
    d.flag("state_only_on_exit", config.globe.state_only_on_exit);
    d.int("state_write_interval", config.globe.state_write_interval);
    d.string("prom_file", config.json.prom_file.as_deref());
    d.int(
        "heatmap_current_interval",
        config.globe.heatmap_current_interval,
    );
    d.int("heatmap_interval", config.globe.heatmap_interval);
    d.flag("heatmap", config.globe.heatmap);
    d.string("heatmap_dir", config.globe.heatmap_dir.as_deref());
    d.int("keep_traces", config.globe.keep_traces);
    d.int("json_trace_interval", config.json.json_trace_interval);
    d.int("traceMax", config.globe.trace_max);
    d.int("traceReserve", config.globe.trace_reserve);
    d.int("traceRecentPoints", config.globe.trace_recent_points);
    d.int("traceCachePoints", config.globe.trace_cache_points);
    d.int("traceChunkPoints", config.globe.trace_chunk_points);
    d.int("traceChunkMaxBytes", config.globe.trace_chunk_max_bytes);
    d.flag("json_globe_index", config.json.json_globe_index);
    d.int("acasFD1", config.json.acas_fd1);
    d.int("acasFD2", config.json.acas_fd2);
    d.flag("json_gzip", config.json.json_gzip);
    d.int("beast_baudrate", config.device.beast_baudrate);
    d.string("beast_serial", config.device.beast_serial.as_deref());
    d.int("net_sndbuf_size", config.net.net_sndbuf_size);
    d.int("netBufSize", config.net.net_buf_size);
    d.int("trace_hist_only", config.globe.trace_hist_only);
    d.int("sbsOverrideSquawk", config.debug.sbs_override_squawk);
    d.float("messageRateMult", config.debug.message_rate_mult);
}

/// Part 9 of 9 of the dump: consecutive entries of `config_fields.inc` (then the `ifile` and
/// `BeastSettings` members, last).
fn dump_part_9(d: &mut Dump, config: &Config) {
    d.uint("binCraftVersion", config.json.bin_craft_version);
    d.flag("userLocationValid", config.receiver.user_location_valid);
    d.flag("userLocationRef", config.receiver.user_location_ref);
    d.flag("biastee", config.device.biastee);
    d.int("onlyBin", config.json.only_bin);
    d.flag("enableBinGz", config.json.enable_bin_gz);
    d.flag("tcpBuffersAuto", config.net.tcp_buffers_auto);
    d.int("apiShutdownDelay", config.api.api_shutdown_delay);
    d.string("ifile.filename", config.device.ifile.filename.as_deref());
    d.int(
        "ifile.input_format",
        config.device.ifile.input_format.as_c(),
    );
    d.flag("ifile.throttle", config.device.ifile.throttle);
    d.flag(
        "BeastSettings.filter_df045",
        config.device.beast.filter_df045,
    );
    d.flag(
        "BeastSettings.filter_df1117",
        config.device.beast.filter_df1117,
    );
    d.flag("BeastSettings.mode_ac", config.device.beast.mode_ac);
    d.flag(
        "BeastSettings.mlat_timestamp",
        config.device.beast.mlat_timestamp,
    );
    d.flag("BeastSettings.fec", config.device.beast.fec);
    d.flag("BeastSettings.crc", config.device.beast.crc);
}

/// `config` as `config_dump` prints it.
pub(crate) fn render_c_dump(config: &Config) -> Vec<u8> {
    let mut dump = Dump { text: Vec::new() };
    let d = &mut dump;
    dump_part_1(d, config);
    dump_part_2(d, config);
    dump_part_3(d, config);
    dump_part_4(d, config);
    dump_part_5(d, config);
    dump_part_6(d, config);
    dump_part_7(d, config);
    dump_part_8(d, config);
    dump_part_9(d, config);
    dump.text
}

#[cfg(test)]
mod tests {
    use super::format_a;

    #[test]
    fn format_a_matches_glibc_spellings() {
        assert_eq!(format_a(0.0), "0x0p+0");
        assert_eq!(format_a(-0.0), "-0x0p+0");
        assert_eq!(format_a(1.0), "0x1p+0");
        assert_eq!(format_a(5.0), "0x1.4p+2");
        assert_eq!(format_a(16.5), "0x1.08p+4");
        assert_eq!(format_a(0.5), "0x1p-1");
        assert_eq!(format_a(-2_000_000.0), "-0x1.e848p+20");
        assert_eq!(format_a(f64::from_bits(1)), "0x0.0000000000001p-1022");
        assert_eq!(format_a(f64::MAX), "0x1.fffffffffffffp+1023");
        assert_eq!(format_a(f64::INFINITY), "inf");
        assert_eq!(format_a(f64::NEG_INFINITY), "-inf");
        assert_eq!(format_a(f64::NAN), "nan");
        assert_eq!(format_a(f64::from_bits(0xfff8_0000_0000_0000)), "-nan");
    }
}
