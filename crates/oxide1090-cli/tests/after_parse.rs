// Copyright (C) 2026 Fred Clausen
// SPDX-License-Identifier: GPL-3.0-or-later

//! `parse_command_line` and `after_parse` (readsb's `parseCommandLine` and `configAfterParse`), two
//! ways.
//!
//! - Unit tests: each of the twenty steps of `configAfterParse`, its derivation and its message,
//!   checked against the C source, and the lines `parseCommandLine` prints around the parse.
//! - Differential tests: fixed lists of argument vectors run through the C reference's real
//!   `configSetDefaults`, `parseCommandLine`, and `configAfterParse` (`config_dump`, no
//!   `HARNESS_STAGE`) and through `parse_command_line` + `after_parse`; the exit status, stdout (the
//!   dump of the final configuration), and the whole of stderr must agree (see
//!   `support/after_diff.rs`). Skipped, not failed, when `OXIDE1090_READSB_HARNESS` is unset; the
//!   skip is reported with `eprintln!`, which test code may do.
//!
//! The reference crashes after `--write-json-globe-index` on any failure; a vector where that
//! happens and Rust exits 1 is counted as a known gap, not a mismatch.

mod support;

#[path = "support/after_diff.rs"]
mod after_diff;

use oxide1090_cli::{
    AfterParse, BufferConsole, CommandLine, Config, HostLimits, ParseEnv, Personality,
    PosixlyCorrect, RlimitNofile, SdrType, VERSION_STRING, after_parse, parse_command_line,
};
use oxide1090_difftest::Harness;

use after_diff::{Verdict, compare, plain_env};

const TIMESTAMPED_READSB: &str = "[<timestamp>] readsb starting up.\n";

const fn host() -> HostLimits {
    HostLimits {
        num_procs: 6,
        rlimit_nofile: RlimitNofile::Limit(1024),
    }
}

/// Defaults as `readsb` would have them, with networking on so that the run does not stop at the
/// `No networking or SDR input selected` check.
fn base() -> Config {
    let mut config = Config::defaults(Personality::Readsb, &host(), &mut BufferConsole::default());
    config.net.net = true;
    config
}

/// Runs `after_parse` and returns the final configuration and what it printed.
#[expect(
    clippy::panic,
    reason = "a test helper: a run that exits where the test expects a configuration is a test failure"
)]
fn finish(config: Config) -> (Config, String) {
    let mut console = BufferConsole::default();
    match after_parse(config, &host(), &mut console) {
        AfterParse::Run(config) => (*config, String::from_utf8_lossy(&console.err).into_owned()),
        AfterParse::Exit(code) => panic!("after_parse exited with {code}"),
    }
}

/// `finish` for a case that must print nothing.
fn finish_quietly(config: Config) -> Config {
    let (config, stderr) = finish(config);
    assert_eq!(stderr, "");
    config
}

/// A C string as the configuration holds it: `Some(bytes)`.
macro_rules! text {
    ($text:expr) => {
        Some(Vec::<u8>::from($text))
    };
}

fn argv(args: &[&str]) -> Vec<Vec<u8>> {
    args.iter().map(|arg| arg.as_bytes().to_vec()).collect()
}

/// What `parse_command_line` + `after_parse` did.
#[derive(Debug)]
enum Run {
    Done(Box<Config>),
    Exit(u8),
    Snip,
}

/// Runs both stages on `args` (`args[0]` is `argv[0]`) with the fixed host. Returns the outcome and
/// everything written to stderr.
fn run(args: &[&str]) -> (Run, String) {
    let mut console = BufferConsole::default();
    let outcome = match parse_command_line(argv(args), &host(), &plain_env(), &mut console) {
        CommandLine::Exit(code) => Run::Exit(code),
        CommandLine::Snip(_) => Run::Snip,
        CommandLine::Parsed(config) => match after_parse(*config, &host(), &mut console) {
            AfterParse::Run(config) => Run::Done(config),
            AfterParse::Exit(code) => Run::Exit(code),
        },
    };
    (outcome, String::from_utf8_lossy(&console.err).into_owned())
}

// ---------------------------------------------------------------------------------------------
// Steps 1 and 2: sdr_buf_samples, trackExpireMax
// ---------------------------------------------------------------------------------------------

#[test]
fn sdr_buf_samples_is_half_the_buffer_size() {
    let mut config = base();
    assert_eq!(config.device.sdr_buf_size, 131_072);
    config.device.sdr_buf_size = 5 * 1024;
    assert_eq!(finish_quietly(config).device.sdr_buf_samples, 2560);
    let mut config = base();
    config.device.sdr_buf_size = 7;
    assert_eq!(finish_quietly(config).device.sdr_buf_samples, 3);
    let mut config = base();
    config.device.sdr_buf_size = u32::MAX;
    assert_eq!(finish_quietly(config).device.sdr_buf_samples, u32::MAX / 2);
}

#[test]
fn track_expire_max_adds_three_minutes_and_a_minute_to_the_jaero_timeout() {
    let config = finish_quietly(base());
    assert_eq!(config.receiver.track_expire_jaero, 1_980_000);
    assert_eq!(config.receiver.track_expire_max, 2_220_000);
    let mut config = base();
    config.receiver.track_expire_jaero = 0;
    assert_eq!(finish_quietly(config).receiver.track_expire_max, 240_000);
    let mut config = base();
    config.receiver.track_expire_jaero = i64::MAX;
    assert_eq!(
        finish_quietly(config).receiver.track_expire_max,
        i64::MAX.wrapping_add(240_000)
    );
}

// ---------------------------------------------------------------------------------------------
// Step 3: gain
// ---------------------------------------------------------------------------------------------

fn with_gain(arg: &str) -> Config {
    let mut config = base();
    config.device.gain_arg = text!(arg);
    config
}

#[test]
fn without_a_gain_option_the_gain_settings_are_untouched() {
    let config = finish_quietly(base());
    assert_eq!(config.device.gain, 999_999);
    assert_eq!(config.device.gain_startup, 0);
    assert!(!config.device.auto_gain);
    assert_eq!(config.device.gain_arg, None);
}

#[test]
fn a_numeric_gain_is_tenths_of_a_db_truncated() {
    let cases = [
        ("49.6", 496),
        ("0", 0),
        ("-3.9", -39),
        ("12.5", 125),
        ("1e1", 100),
        ("0x10", 160),
        ("garbage", 0),
        ("", 0),
        (" 7", 70),
        ("0.05", 0),
        ("59.9", 599),
    ];
    for (arg, gain) in cases {
        let config = finish_quietly(with_gain(arg));
        assert_eq!(config.device.gain, gain, "{arg:?}");
        assert_eq!(config.device.gain_startup, 8, "{arg:?}");
        assert!(!config.device.auto_gain, "{arg:?}");
        assert!(!config.device.gain_quiet, "{arg:?}");
        assert_eq!(config.device.min_gain, 0, "{arg:?}");
        assert_eq!(config.device.gain_arg, None, "{arg:?}");
    }
}

#[test]
fn an_unrepresentable_gain_is_the_reference_builds_float_to_int_result() {
    #[cfg(not(target_arch = "aarch64"))]
    let (nan, huge, negative) = (i32::MIN, i32::MIN, i32::MIN);
    #[cfg(target_arch = "aarch64")]
    let (nan, huge, negative) = (0, i32::MAX, i32::MIN);
    for (arg, gain) in [("nan", nan), ("1e30", huge), ("-1e30", negative)] {
        assert_eq!(finish_quietly(with_gain(arg)).device.gain, gain, "{arg:?}");
    }
}

#[test]
fn auto_gain_is_refused_for_every_device_type_of_the_default_build() {
    for arg in ["auto", "AUTO", "Auto-Verbose", "autoXYZ", "auto,10,1,2,3"] {
        for sdr_type in [
            SdrType::None,
            SdrType::Ifile,
            SdrType::ModesBeast,
            SdrType::Gns,
        ] {
            let mut config = with_gain(arg);
            config.device.sdr_type = sdr_type;
            config.net.net = true;
            let (config, stderr) = finish(config);
            assert_eq!(
                stderr, "autogain not supported for non rtl-sdr devices\n",
                "{arg:?}"
            );
            assert_eq!(config.device.gain, 999_999, "{arg:?}");
            assert!(!config.device.auto_gain, "{arg:?}");
            assert_eq!(config.device.gain_startup, 8, "{arg:?}");
            assert_eq!(config.device.gain_arg, None, "{arg:?}");
        }
    }
}

#[test]
fn a_word_that_only_contains_auto_is_a_number() {
    let config = finish_quietly(with_gain("xauto"));
    assert_eq!(config.device.gain, 0);
    let config = finish_quietly(with_gain("aut"));
    assert_eq!(config.device.gain, 0);
}

fn rtl_sdr(gain_arg: Option<&str>) -> (Config, String) {
    let mut config = base();
    config.device.sdr_type = SdrType::RtlSdr;
    config.device.gain_arg = gain_arg.map(|arg| arg.as_bytes().to_vec());
    finish(config)
}

#[test]
fn an_rtl_sdr_without_a_gain_option_starts_automatic_gain() {
    let (config, stderr) = rtl_sdr(None);
    assert_eq!(
        stderr,
        "autogain enabled, silent mode, suppressing gain changing messages\n\
         lowestGain:  0.0 noiseLowThreshold:  34 noiseHighThreshold:  36 loudThreshold: 243\n"
    );
    assert!(config.device.auto_gain);
    assert!(config.device.gain_quiet);
    assert_eq!(config.device.gain, 300);
    assert_eq!(config.device.min_gain, 0);
    assert_eq!(config.device.gain_startup, 8);
    assert_eq!(config.device.noise_low_threshold, 34);
    assert_eq!(config.device.noise_high_threshold, 36);
    assert_eq!(config.device.loud_threshold, 243);
}

#[test]
fn rtl_sdr_automatic_gain_reads_its_comma_separated_tokens() {
    let (config, stderr) = rtl_sdr(Some("auto-verbose,50.5,1,2,3"));
    assert_eq!(
        stderr,
        "autogain enabled, verbose mode\n\
         lowestGain: 50.5 noiseLowThreshold:   1 noiseHighThreshold:   2 loudThreshold:   3\n"
    );
    assert!(!config.device.gain_quiet);
    assert_eq!(config.device.min_gain, 505);
    assert_eq!(config.device.gain, 505);
    assert_eq!(
        (
            config.device.noise_low_threshold,
            config.device.noise_high_threshold,
            config.device.loud_threshold
        ),
        (1, 2, 3)
    );
}

#[test]
fn rtl_sdr_automatic_gain_keeps_300_when_the_minimum_is_lower_and_reads_empty_tokens_as_zero() {
    let (config, stderr) = rtl_sdr(Some("auto,,,"));
    assert_eq!(
        stderr,
        "autogain enabled, silent mode, suppressing gain changing messages\n\
         lowestGain:  0.0 noiseLowThreshold:   0 noiseHighThreshold:   0 loudThreshold: 243\n"
    );
    assert_eq!(config.device.gain, 300);
    let (config, _) = rtl_sdr(Some("auto,10"));
    assert_eq!(config.device.min_gain, 100);
    assert_eq!(config.device.gain, 300);
}

#[test]
fn rtl_sdr_thresholds_are_unsigned_and_printed_as_signed_ints() {
    let (config, stderr) = rtl_sdr(Some("autoX,-2.5,-1,4000000000,7"));
    assert_eq!(config.device.min_gain, -25);
    assert_eq!(config.device.noise_low_threshold, u32::MAX);
    assert_eq!(config.device.noise_high_threshold, 4_000_000_000);
    assert!(stderr.ends_with(
        "lowestGain: -2.5 noiseLowThreshold:  -1 noiseHighThreshold: -294967296 loudThreshold:   7\n"
    ));
}

#[test]
fn an_rtl_sdr_with_a_numeric_gain_does_not_start_automatic_gain() {
    let (config, stderr) = rtl_sdr(Some("12"));
    assert_eq!(stderr, "");
    assert_eq!(config.device.gain, 120);
    assert!(!config.device.auto_gain);
    assert_eq!(config.device.gain_arg, None);
}

// ---------------------------------------------------------------------------------------------
// Steps 4 and 5: traces
// ---------------------------------------------------------------------------------------------

const fn trace_sizes(config: &Config) -> (i64, i32, i32, i32, i32, i32, i32) {
    (
        config.globe.keep_traces,
        config.globe.trace_max,
        config.globe.trace_reserve,
        config.globe.trace_chunk_points,
        config.globe.trace_chunk_max_bytes,
        config.globe.trace_recent_points,
        config.globe.trace_cache_points,
    )
}

#[test]
fn by_default_no_traces_are_kept_and_the_sizes_are_the_base_ones() {
    let config = finish_quietly(base());
    assert_eq!(trace_sizes(&config), (0, 10_800, 16, 128, 16_384, 92, 100));
    assert!(!config.globe.write_traces);
    assert_eq!(config.debug.trace_last_max, 0);
}

#[test]
fn a_globe_index_keeps_traces_for_25_hours_and_writes_them() {
    let mut config = base();
    config.json.json_globe_index = true;
    let config = finish_quietly(config);
    assert_eq!(
        trace_sizes(&config),
        (90_000_000, 280_800, 16, 128, 16_384, 92, 100)
    );
    assert!(config.globe.write_traces);
}

#[test]
fn a_globe_history_directory_alone_does_the_same() {
    let mut config = base();
    config.globe.globe_history_dir = text!("/g");
    let config = finish_quietly(config);
    assert_eq!(config.globe.keep_traces, 90_000_000);
    assert_eq!(config.globe.trace_max, 280_800);
    assert!(config.globe.write_traces);
}

#[test]
fn trace_focus_keeps_traces_for_35_minutes_without_writing_them() {
    let mut config = base();
    config.debug.trace_focus = 0x00ab_cdef;
    let config = finish_quietly(config);
    assert_eq!(config.globe.keep_traces, 2_100_000);
    assert_eq!(config.globe.trace_max, 17_100);
    assert!(!config.globe.write_traces);
}

#[test]
fn a_heatmap_with_a_directory_keeps_traces_for_35_minutes() {
    let mut config = base();
    config.globe.heatmap = true;
    config.globe.heatmap_dir = text!("/h");
    let config = finish_quietly(config);
    assert_eq!(config.globe.keep_traces, 2_100_000);
    assert!(config.globe.heatmap);
}

#[test]
fn the_globe_rules_win_over_the_heatmap_rule() {
    let mut config = base();
    config.globe.heatmap = true;
    config.json.json_globe_index = true;
    config.globe.globe_history_dir = text!("/g");
    let config = finish_quietly(config);
    assert_eq!(config.globe.keep_traces, 90_000_000);
    assert!(config.globe.write_traces);
}

#[test]
fn the_last_trace_count_survives_only_with_a_history_directory_and_is_a_multiple_of_four() {
    let cases = [
        (96, 96),
        (130, 132),
        (1, 4),
        (4, 4),
        (5, 8),
        (0, 0),
        (-4, 0),
        (i32::MIN, 0),
        (i32::MAX - 3, i32::MAX - 3),
        (i32::MAX, i32::MIN),
    ];
    for (given, expected) in cases {
        let mut config = base();
        config.globe.globe_history_dir = text!("/g");
        config.debug.trace_last_max = given;
        assert_eq!(
            finish_quietly(config).debug.trace_last_max,
            expected,
            "{given}"
        );
        let mut config = base();
        config.json.json_globe_index = true;
        config.debug.trace_last_max = given;
        assert_eq!(finish_quietly(config).debug.trace_last_max, 0, "{given}");
    }
}

#[test]
fn a_short_trace_interval_doubles_the_chunk_size() {
    let cases: [(i64, i64, i32, i32); 11] = [
        (i64::MIN, 1, 256, 32_768),
        (-5_000, 1, 256, 32_768),
        (0, 1, 256, 32_768),
        (1, 1, 256, 32_768),
        (999, 999, 256, 32_768),
        (1_000, 1_000, 256, 32_768),
        (3_999, 3_999, 256, 32_768),
        (4_000, 4_000, 128, 16_384),
        (20_000, 20_000, 128, 16_384),
        (30_000, 30_000, 128, 16_384),
        (i64::MAX, i64::MAX, 128, 16_384),
    ];
    for (given, interval, points, bytes_max) in cases {
        let mut config = base();
        config.json.json_trace_interval = given;
        let config = finish_quietly(config);
        assert_eq!(config.json.json_trace_interval, interval, "{given}");
        assert_eq!(config.globe.trace_chunk_points, points, "{given}");
        assert_eq!(config.globe.trace_chunk_max_bytes, bytes_max, "{given}");
    }
}

#[test]
fn verbose_prints_the_chunk_size_line() {
    let mut config = base();
    config.debug.verbose = true;
    let (_, stderr) = finish(config);
    assert_eq!(
        stderr,
        "traceChunkPoints: 128 size: 5600 traceChunkMaxBytes 16384\n"
    );
    let mut config = base();
    config.debug.verbose = true;
    config.json.json_trace_interval = 1_000;
    let (_, stderr) = finish(config);
    assert_eq!(
        stderr,
        "traceChunkPoints: 256 size: 11200 traceChunkMaxBytes 32768\n"
    );
}

// ---------------------------------------------------------------------------------------------
// Steps 6 to 8: processors, preamble threshold, Mode A/C, decode_all
// ---------------------------------------------------------------------------------------------

#[test]
fn the_processor_count_comes_from_the_host() {
    for count in [1, 2, 6, 4096] {
        let limits = HostLimits {
            num_procs: count,
            rlimit_nofile: RlimitNofile::Limit(1024),
        };
        let mut console = BufferConsole::default();
        let AfterParse::Run(config) = after_parse(base(), &limits, &mut console) else {
            panic!("expected Run");
        };
        assert_eq!(config.host.num_procs, count);
    }
    let limits = HostLimits {
        num_procs: 0,
        rlimit_nofile: RlimitNofile::Limit(1024),
    };
    let AfterParse::Run(config) = after_parse(base(), &limits, &mut BufferConsole::default())
    else {
        panic!("expected Run");
    };
    assert_eq!(config.host.num_procs, 1);
}

#[test]
fn an_unset_preamble_threshold_becomes_58_and_a_set_one_stays() {
    assert_eq!(finish_quietly(base()).decode.preamble_threshold, 58);
    for set in [1, 40, 58, 400, u32::MAX] {
        let mut config = base();
        config.decode.preamble_threshold = set;
        assert_eq!(finish_quietly(config).decode.preamble_threshold, set);
    }
}

#[test]
fn mode_ac_turns_automatic_mode_ac_off() {
    let mut config = base();
    config.decode.mode_ac = true;
    config.decode.mode_ac_auto = true;
    let config = finish_quietly(config);
    assert!(config.decode.mode_ac);
    assert!(!config.decode.mode_ac_auto);
    let mut config = base();
    config.decode.mode_ac_auto = true;
    assert!(finish_quietly(config).decode.mode_ac_auto);
}

#[test]
fn decode_all_follows_not_being_quiet() {
    let config = finish_quietly(base());
    assert!(!config.decode.quiet);
    assert!(config.decode.decode_all);
    let mut config = base();
    config.decode.quiet = true;
    assert!(!finish_quietly(config).decode.decode_all);
    let mut config = base();
    config.decode.quiet = true;
    config.decode.decode_all = true;
    assert!(finish_quietly(config).decode.decode_all);
}

// ---------------------------------------------------------------------------------------------
// Step 9: viewadsb's default connector
// ---------------------------------------------------------------------------------------------

fn viewadsb() -> Config {
    let mut config = Config::defaults(
        Personality::Viewadsb,
        &host(),
        &mut BufferConsole::default(),
    );
    config.net.net = true;
    config
}

#[test]
fn viewadsb_without_a_connector_gets_the_default_one() {
    let config = finish_quietly(viewadsb());
    assert_eq!(config.net.net_connectors.len(), 1);
    let connector = config.net.net_connectors.first().expect("one connector");
    assert_eq!(connector.connect_string, text!("127.0.0.1"));
    assert_eq!(connector.address, text!("127.0.0.1"));
    assert_eq!(connector.address0, text!("127.0.0.1"));
    assert_eq!(connector.port, text!("30005"));
    assert_eq!(connector.port0, text!("30005"));
    assert_eq!(connector.protocol, text!("beast_in"));
    assert_eq!(connector.address1, None);
    assert_eq!(connector.port1, None);
    assert_eq!(connector.uuid, None);
    assert!(!connector.silent_fail);
}

#[test]
fn viewadsb_with_a_connector_of_its_own_does_not_get_the_default() {
    let (outcome, stderr) = run(&["viewadsb", "--net-connector=10.0.0.1,1234,raw_in"]);
    let Run::Done(config) = outcome else {
        panic!("expected a configuration, stderr: {stderr}");
    };
    assert_eq!(config.net.net_connectors.len(), 1);
    let connector = config.net.net_connectors.first().expect("one connector");
    assert_eq!(connector.address, text!("10.0.0.1"));
    assert_eq!(connector.protocol, text!("raw_in"));
}

#[test]
fn readsb_never_gets_a_default_connector() {
    assert_eq!(finish_quietly(base()).net.net_connectors, Vec::new());
}

// ---------------------------------------------------------------------------------------------
// Step 10: heatmap
// ---------------------------------------------------------------------------------------------

#[test]
fn a_heatmap_without_anywhere_to_go_is_disabled() {
    let mut config = base();
    config.globe.heatmap = true;
    let (config, stderr) = finish(config);
    assert_eq!(
        stderr,
        "Heatmap requires globe history dir or heatmap dir to be set, disabling heatmap!\n"
    );
    assert!(!config.globe.heatmap);
    // keep_traces is decided before the heatmap check, so the 35 minutes remain.
    assert_eq!(config.globe.keep_traces, 2_100_000);
}

#[test]
fn a_heatmap_with_either_directory_stays_enabled() {
    let mut config = base();
    config.globe.heatmap = true;
    config.globe.globe_history_dir = text!("/g");
    assert!(finish_quietly(config).globe.heatmap);
    let mut config = base();
    config.globe.heatmap = true;
    config.globe.heatmap_dir = text!("/h");
    assert!(finish_quietly(config).globe.heatmap);
    assert!(!finish_quietly(base()).globe.heatmap);
}

// ---------------------------------------------------------------------------------------------
// Steps 11 to 15: location, outline, reliability, persistence
// ---------------------------------------------------------------------------------------------

fn at(lat: f64, lon: f64) -> Config {
    let mut config = base();
    config.receiver.f_user_lat = lat;
    config.receiver.f_user_lon = lon;
    config.receiver.lat_string = text!(lat.to_string());
    config.receiver.lon_string = text!(lon.to_string());
    config
}

const fn location(config: &Config) -> (u64, u64, bool) {
    (
        config.receiver.f_user_lat.to_bits(),
        config.receiver.f_user_lon.to_bits(),
        config.receiver.user_location_valid,
    )
}

#[test]
fn an_unset_location_is_not_valid_and_prints_nothing() {
    let config = finish_quietly(base());
    assert_eq!(location(&config), (0, 0, false));
    let config = finish_quietly(at(-0.0, -0.0));
    assert!(!config.receiver.user_location_valid);
}

#[test]
fn a_location_out_of_range_is_reported_and_zeroed() {
    for (lat, lon) in [
        (91.0, 5.0),
        (-90.5, 5.0),
        (5.0, 361.0),
        (5.0, -180.5),
        (f64::INFINITY, 0.0),
        (0.0, f64::NEG_INFINITY),
    ] {
        let (config, stderr) = finish(at(lat, lon));
        assert_eq!(
            stderr,
            format!("INVALID lat: {lat}, lon: {lon}\n"),
            "{lat} {lon}"
        );
        assert_eq!(location(&config), (0, 0, false), "{lat} {lon}");
    }
}

#[test]
fn the_invalid_message_prints_the_raw_strings_and_a_null_one_as_null() {
    let mut config = at(100.0, 5.0);
    config.receiver.lat_string = text!("1e2");
    config.receiver.lon_string = None;
    let (_, stderr) = finish(config);
    assert_eq!(stderr, "INVALID lat: 1e2, lon: (null)\n");
}

#[test]
fn the_limits_themselves_are_valid_and_a_longitude_above_180_wraps() {
    for (lat, lon, expected_lon) in [
        (90.0, 360.0, 0.0),
        (-90.0, -180.0, -180.0),
        (10.0, 180.0, 180.0),
        (10.0, 180.5, -179.5),
        (10.0, 270.0, -90.0),
    ] {
        let (config, stderr) = finish(at(lat, lon));
        assert_eq!(config.receiver.f_user_lon, expected_lon, "{lat} {lon}");
        assert!(stderr.starts_with("Using lat: "), "{stderr}");
    }
    // 360 wraps to 0.0 and the latitude is not zero, so the location is valid.
    assert!(finish(at(90.0, 360.0)).0.receiver.user_location_valid);
}

#[test]
fn a_nan_coordinate_passes_every_check() {
    let (config, stderr) = finish(at(f64::NAN, 5.0));
    assert!(config.receiver.user_location_valid);
    assert_eq!(
        stderr,
        "Using lat: nan, lon: 5.000000 (location accuracy: exact)\n"
    );
    let (config, stderr) = finish(at(1.0, -f64::NAN));
    assert!(config.receiver.user_location_valid);
    assert_eq!(
        stderr,
        "Using lat: 1.000000, lon: -nan (location accuracy: exact)\n"
    );
}

#[test]
fn each_accuracy_rounds_and_describes_the_location() {
    let cases = [
        (
            2,
            2,
            "exact",
            12.345_678_9_f64,
            7.891_234_6_f64,
            "12.345679",
            "7.891235",
        ),
        (
            1,
            1,
            "rounded to 2 decimals",
            12.3456,
            7.891,
            "12.350000",
            "7.890000",
        ),
        (
            3,
            3,
            "rounded to 1 decimal",
            12.3456,
            7.891,
            "12.300000",
            "7.900000",
        ),
        (
            4,
            4,
            "rounded to 0 decimals",
            2.5,
            3.5,
            "2.000000",
            "4.000000",
        ),
        (
            0,
            0,
            "rounded to 0 decimals, only used internally",
            -2.5,
            -3.5,
            "-2.000000",
            "-4.000000",
        ),
        (
            7,
            0,
            "rounded to 0 decimals, only used internally",
            1.5,
            0.4,
            "2.000000",
            "0.000000",
        ),
        (
            -1,
            0,
            "rounded to 0 decimals, only used internally",
            1.4,
            0.6,
            "1.000000",
            "1.000000",
        ),
    ];
    for (given, kept, text, lat, lon, lat_text, lon_text) in cases {
        let mut config = at(lat, lon);
        config.json.json_location_accuracy = given;
        let (config, stderr) = finish(config);
        assert_eq!(
            stderr,
            format!("Using lat: {lat_text}, lon: {lon_text} (location accuracy: {text})\n"),
            "{given}"
        );
        assert_eq!(config.json.json_location_accuracy, kept, "{given}");
        assert!(config.receiver.user_location_valid, "{given}");
    }
}

#[test]
fn an_accuracy_is_only_normalised_when_the_location_is_valid() {
    let mut config = base();
    config.json.json_location_accuracy = 7;
    assert_eq!(finish_quietly(config).json.json_location_accuracy, 7);
}

#[test]
fn rounding_keeps_the_sign_of_zero() {
    let mut config = at(-0.4, 0.2);
    config.json.json_location_accuracy = 4;
    let (config, stderr) = finish(config);
    assert_eq!(
        stderr,
        "Using lat: -0.000000, lon: 0.000000 (location accuracy: rounded to 0 decimals)\n"
    );
    assert_eq!(config.receiver.f_user_lat.to_bits(), (-0.0_f64).to_bits());
    assert!(config.receiver.user_location_valid);
}

#[test]
fn six_decimals_round_half_to_even_like_glibc() {
    let (_, stderr) = finish(at(0.007_812_5, 1.0));
    assert_eq!(
        stderr,
        "Using lat: 0.007812, lon: 1.000000 (location accuracy: exact)\n"
    );
    let (_, stderr) = finish(at(0.023_437_5, 1.0));
    assert_eq!(
        stderr,
        "Using lat: 0.023438, lon: 1.000000 (location accuracy: exact)\n"
    );
}

fn with_outline(location_valid: bool, json_dir: bool, accuracy: i8) -> bool {
    let mut config = if location_valid {
        at(10.0, 20.0)
    } else {
        base()
    };
    config.json.json_dir = json_dir.then(|| b"/j".to_vec()).or(None);
    config.json.json_location_accuracy = accuracy;
    assert!(config.json.outline_json);
    finish(config).0.json.outline_json
}

#[test]
fn the_outline_needs_a_location_a_json_directory_and_a_nonzero_accuracy() {
    assert!(with_outline(true, true, 2));
    assert!(with_outline(true, true, 1));
    assert!(with_outline(true, true, 4));
    assert!(!with_outline(false, true, 2));
    assert!(!with_outline(true, false, 2));
    assert!(!with_outline(true, true, 0));
    // An accuracy C does not know is rewritten to 0 for a valid location, which disables it.
    assert!(!with_outline(true, true, 9));
    // The same accuracy without a location is not rewritten, but there is no location anyway.
    assert!(!with_outline(false, false, 0));
}

fn reliable(location_valid: bool, max_range: f64, given: i32) -> i32 {
    let mut config = if location_valid {
        at(10.0, 20.0)
    } else {
        base()
    };
    config.receiver.max_range = max_range;
    config.json.json_reliable = given;
    finish(config).0.json.json_reliable
}

#[test]
fn the_unset_reliability_is_1_with_a_location_and_a_range_and_2_otherwise() {
    assert_eq!(reliable(true, 833_400.0, -13), 1);
    assert_eq!(reliable(true, f64::NAN, -13), 1);
    assert_eq!(reliable(true, f64::INFINITY, -13), 1);
    assert_eq!(reliable(true, 0.0, -13), 2);
    assert_eq!(reliable(false, 833_400.0, -13), 2);
    assert_eq!(reliable(false, 0.0, -13), 2);
    for given in [-1, 0, 1, 2, 3, 4] {
        assert_eq!(reliable(true, 833_400.0, given), given);
    }
}

fn reference(location_valid: bool, max_range: f64) -> bool {
    let mut config = if location_valid {
        at(10.0, 20.0)
    } else {
        base()
    };
    config.receiver.max_range = max_range;
    finish(config).0.receiver.user_location_ref
}

#[test]
fn the_location_is_a_reference_when_there_is_a_range_below_800_nautical_miles() {
    assert!(reference(true, 833_400.0));
    assert!(reference(true, 1_481_599.9));
    assert!(reference(true, -5.0));
    assert!(!reference(true, 1_481_600.0));
    assert!(!reference(true, f64::NAN));
    assert!(!reference(true, f64::INFINITY));
    assert!(!reference(true, 0.0));
    assert!(!reference(false, 833_400.0));
}

#[test]
fn position_persistence_is_raised_to_the_reliability_with_a_message() {
    let mut config = base();
    config.json.json_reliable = 4;
    config.receiver.position_persistence = 2;
    let (config, stderr) = finish(config);
    assert_eq!(
        stderr,
        "position-persistence must be >= json-reliable! setting position-persistence: 4\n"
    );
    assert_eq!(config.receiver.position_persistence, 4);

    let mut config = base();
    config.json.json_reliable = -1;
    config.receiver.position_persistence = -5;
    let (config, stderr) = finish(config);
    assert_eq!(
        stderr,
        "position-persistence must be >= json-reliable! setting position-persistence: 0\n"
    );
    assert_eq!(config.receiver.position_persistence, 0);
}

#[test]
fn position_persistence_that_is_high_enough_is_left_alone() {
    assert_eq!(finish_quietly(base()).receiver.position_persistence, 4);
    let mut config = base();
    config.json.json_reliable = 4;
    config.receiver.position_persistence = 4;
    assert_eq!(finish_quietly(config).receiver.position_persistence, 4);
}

#[test]
fn the_unset_reliability_is_resolved_before_persistence_is_compared() {
    let mut config = at(10.0, 20.0);
    config.receiver.position_persistence = 0;
    let (config, stderr) = finish(config);
    assert_eq!(config.json.json_reliable, 1);
    assert_eq!(config.receiver.position_persistence, 1);
    assert!(stderr.ends_with("setting position-persistence: 1\n"));
}

// ---------------------------------------------------------------------------------------------
// Steps 16 to 18: network clamps
// ---------------------------------------------------------------------------------------------

fn with_sdr(sdr_type: SdrType) -> Config {
    let mut config = base();
    config.device.sdr_type = sdr_type;
    config
}

#[test]
fn the_flush_size_is_at_least_750() {
    for (given, expected) in [
        (i32::MIN, 750),
        (0, 750),
        (749, 750),
        (750, 750),
        (751, 751),
    ] {
        let mut config = base();
        config.net.net_output_flush_size = given;
        assert_eq!(
            finish_quietly(config).net.net_output_flush_size,
            expected,
            "{given}"
        );
    }
}

#[test]
fn the_flush_interval_is_clamped_to_0_to_500() {
    for (given, expected) in [
        (i32::MIN, 0),
        (-3, 0),
        (0, 0),
        (51, 51),
        (500, 500),
        (501, 500),
    ] {
        let mut config = base();
        config.net.net_output_flush_interval = given;
        assert_eq!(
            finish_quietly(config).net.net_output_flush_interval,
            expected,
            "{given}"
        );
    }
}

#[test]
fn a_device_that_runs_the_network_tasks_itself_flushes_on_every_call() {
    for (sdr_type, given, expected) in [
        (SdrType::None, 50, 50),
        (SdrType::Ifile, 50, 0),
        (SdrType::Ifile, 1, 0),
        (SdrType::Ifile, 51, 51),
        (SdrType::ModesBeast, 50, 50),
        (SdrType::Gns, 50, 50),
        (SdrType::RtlSdr, 50, 0),
    ] {
        let mut config = with_sdr(sdr_type);
        config.net.net_output_flush_interval = given;
        config.device.gain_arg = text!("1");
        assert_eq!(
            finish_quietly(config).net.net_output_flush_interval,
            expected,
            "{sdr_type:?} {given}"
        );
    }
}

#[test]
fn the_beast_reduce_flush_interval_inherits_the_clamped_interval() {
    let mut config = with_sdr(SdrType::Ifile);
    config.net.net_output_flush_interval_beast_reduce = -1;
    let config = finish_quietly(config);
    assert_eq!(config.net.net_output_flush_interval_beast_reduce, 0);

    let mut config = base();
    config.net.net_output_flush_interval = 900;
    config.net.net_output_flush_interval_beast_reduce = -1;
    assert_eq!(
        finish_quietly(config)
            .net
            .net_output_flush_interval_beast_reduce,
        500
    );

    let mut config = base();
    config.net.net_output_flush_interval_beast_reduce = 7;
    assert_eq!(
        finish_quietly(config)
            .net
            .net_output_flush_interval_beast_reduce,
        7
    );
}

#[test]
fn the_buffer_exponent_is_clamped_with_a_message() {
    let mut config = base();
    config.net.net_sndbuf_size = 8;
    let (config, stderr) = finish(config);
    assert_eq!(
        stderr,
        "automatically clamping --net-buffer to 7 which is 1048576 bytes\n"
    );
    assert_eq!(config.net.net_sndbuf_size, 7);
    assert_eq!(config.net.net_buf_size, 1_048_576);

    let mut config = base();
    config.net.net_sndbuf_size = -1;
    let (config, stderr) = finish(config);
    assert_eq!(
        stderr,
        "automatically clamping --net-buffer to 0 which is 8192 bytes\n"
    );
    assert_eq!(config.net.net_sndbuf_size, 0);
    assert_eq!(config.net.net_buf_size, 8192);

    for (given, size) in [(0, 8192), (1, 16_384), (4, 131_072), (7, 1_048_576)] {
        let mut config = base();
        config.net.net_sndbuf_size = given;
        let config = finish_quietly(config);
        assert_eq!(config.net.net_buf_size, size, "{given}");
        assert_eq!(config.net.net_sndbuf_size, given, "{given}");
    }
}

#[test]
fn the_writer_buffer_holds_twice_the_flush_size_and_the_net_buffer_holds_the_writer_buffer() {
    let config = finish_quietly(base());
    assert_eq!(config.net.writer_buf_size, 8192);
    assert_eq!(config.net.net_buf_size, 16_384);

    let mut config = base();
    config.net.net_output_flush_size = 10_000;
    let config = finish_quietly(config);
    assert_eq!(config.net.writer_buf_size, 20_000);
    assert_eq!(config.net.net_buf_size, 20_000);

    let mut config = base();
    config.net.net_sndbuf_size = 0;
    config.net.net_output_flush_size = 4096;
    let config = finish_quietly(config);
    assert_eq!(config.net.writer_buf_size, 8192);
    assert_eq!(config.net.net_buf_size, 8192);
}

#[test]
fn a_flush_size_whose_double_overflows_wraps_to_the_8k_minimum() {
    let mut config = base();
    config.net.net_output_flush_size = 2_000_000_000;
    let config = finish_quietly(config);
    assert_eq!(config.net.writer_buf_size, 8192);
    assert_eq!(config.net.net_buf_size, 16_384);
}

#[test]
fn the_connector_delay_is_clamped_to_50_ms_to_10_minutes() {
    for (given, expected) in [
        (i64::MIN, 50),
        (0, 50),
        (50, 50),
        (51, 51),
        (15_000, 15_000),
        (600_000, 600_000),
        (600_001, 600_000),
        (i64::MAX, 600_000),
    ] {
        let mut config = base();
        config.net.net_connector_delay = given;
        assert_eq!(
            finish_quietly(config).net.net_connector_delay,
            expected,
            "{given}"
        );
    }
}

// ---------------------------------------------------------------------------------------------
// Step 19: device and network mode
// ---------------------------------------------------------------------------------------------

const NOTHING_SELECTED: &str = "No networking or SDR input selected, exiting! Try '--device-type rtlsdr'! See 'readsb --help'\n";

#[test]
fn no_device_and_no_network_ends_the_run_with_status_1() {
    let mut console = BufferConsole::default();
    let config = Config::defaults(Personality::Readsb, &host(), &mut console);
    let mut console = BufferConsole::default();
    let result = after_parse(config, &host(), &mut console);
    assert_eq!(result, AfterParse::Exit(1));
    assert_eq!(String::from_utf8_lossy(&console.err), NOTHING_SELECTED);
}

#[test]
fn the_exit_message_follows_the_messages_printed_before_it() {
    let mut config = Config::defaults(Personality::Readsb, &host(), &mut BufferConsole::default());
    config.net.net_sndbuf_size = 9;
    let mut console = BufferConsole::default();
    assert_eq!(
        after_parse(config, &host(), &mut console),
        AfterParse::Exit(1)
    );
    assert_eq!(
        String::from_utf8_lossy(&console.err),
        format!(
            "automatically clamping --net-buffer to 7 which is 1048576 bytes\n{NOTHING_SELECTED}"
        )
    );
}

#[test]
fn without_a_device_networking_makes_it_net_only() {
    let config = finish_quietly(base());
    assert!(config.net.net);
    assert!(config.net.net_only);
    let mut config = Config::defaults(Personality::Readsb, &host(), &mut BufferConsole::default());
    config.net.net_only = true;
    let config = finish_quietly(config);
    assert!(!config.net.net);
    assert!(config.net.net_only);
}

#[test]
fn a_beast_type_turns_networking_on() {
    for sdr_type in [SdrType::ModesBeast, SdrType::Gns] {
        let mut config =
            Config::defaults(Personality::Readsb, &host(), &mut BufferConsole::default());
        config.device.sdr_type = sdr_type;
        let config = finish_quietly(config);
        assert!(config.net.net, "{sdr_type:?}");
        assert!(config.net.net_only, "{sdr_type:?}");
    }
}

#[test]
fn any_other_device_turns_net_only_off_and_leaves_net_alone() {
    for sdr_type in [SdrType::Ifile, SdrType::RtlSdr] {
        let mut config = with_sdr(sdr_type);
        config.net.net_only = true;
        config.device.gain_arg = text!("1");
        let config = finish_quietly(config);
        assert!(config.net.net, "{sdr_type:?}");
        assert!(!config.net.net_only, "{sdr_type:?}");
    }
}

// ---------------------------------------------------------------------------------------------
// Step 20: descriptors
// ---------------------------------------------------------------------------------------------

#[test]
fn the_api_takes_half_of_the_descriptors() {
    let config = finish_quietly(base());
    assert_eq!(config.host.max_fds, 992);
    assert_eq!(config.host.max_fds_api, 0);
    assert_eq!(config.host.max_fds_net, 992);

    let mut config = base();
    config.api.api = true;
    let config = finish_quietly(config);
    assert_eq!(config.host.max_fds_api, 496);
    assert_eq!(config.host.max_fds_net, 496);

    let mut config = base();
    config.api.api = true;
    config.host.max_fds = 993;
    let config = finish_quietly(config);
    assert_eq!(config.host.max_fds_api, 496);
    assert_eq!(config.host.max_fds_net, 496);
}

// ---------------------------------------------------------------------------------------------
// parse_command_line
// ---------------------------------------------------------------------------------------------

fn parse(args: &[&str], env: ParseEnv) -> (CommandLine, BufferConsole) {
    let mut console = BufferConsole::default();
    let result = parse_command_line(argv(args), &host(), &env, &mut console);
    (result, console)
}

fn parsed(result: CommandLine) -> Option<Config> {
    match result {
        CommandLine::Parsed(config) => Some(*config),
        CommandLine::Exit(_) | CommandLine::Snip(_) => None,
    }
}

fn stderr_of(console: &BufferConsole) -> String {
    String::from_utf8_lossy(&console.err).into_owned()
}

#[test]
fn a_successful_parse_prints_the_command_line_the_starting_up_line_and_the_version() {
    let (result, console) = parse(&["readsb", "--net", "--lat=1"], plain_env());
    assert_eq!(
        stderr_of(&console),
        format!("invoked by: readsb --net --lat=1\n{TIMESTAMPED_READSB}{VERSION_STRING}\n")
    );
    assert_eq!(console.out, b"");
    let config = parsed(result).expect("the command line parsed");
    assert!(config.net.net);
    assert_eq!(config.personality, Personality::Readsb);
    assert!(!config.decode.viewadsb);
    // Nothing is derived yet: that is `after_parse`'s job.
    assert_eq!(config.device.sdr_buf_samples, 0);
    assert_eq!(config.host.num_procs, 0);
}

#[test]
fn a_bare_command_line_parses() {
    let (result, console) = parse(&["readsb"], plain_env());
    assert_eq!(
        stderr_of(&console),
        format!("invoked by: readsb\n{TIMESTAMPED_READSB}{VERSION_STRING}\n")
    );
    assert!(matches!(result, CommandLine::Parsed(_)));
}

#[test]
fn an_empty_argument_vector_parses_as_readsb() {
    let (result, console) = parse(&[], plain_env());
    assert_eq!(
        stderr_of(&console),
        format!("invoked by: \n{TIMESTAMPED_READSB}{VERSION_STRING}\n")
    );
    assert_eq!(
        parsed(result).expect("the command line parsed").personality,
        Personality::Readsb
    );
}

#[test]
fn the_defaults_warnings_come_before_everything_else() {
    let limits = HostLimits {
        num_procs: 2,
        rlimit_nofile: RlimitNofile::Limit(10),
    };
    let mut console = BufferConsole::default();
    let result = parse_command_line(argv(&["readsb"]), &limits, &plain_env(), &mut console);
    assert!(matches!(result, CommandLine::Parsed(_)));
    let stderr = stderr_of(&console);
    assert!(
        stderr.starts_with("WARNING: getrlimit(RLIMIT_NOFILE, &limits) returned less than 64 fds"),
        "{stderr}"
    );
    assert!(
        stderr.contains("Fix RLIMIT!\ninvoked by: readsb\n"),
        "{stderr}"
    );
}

#[test]
fn viewadsb_is_preset_before_the_options_and_says_so_in_its_starting_up_line() {
    for argv0 in [
        "viewadsb",
        "/usr/bin/oxide1090-viewadsb",
        "/opt/viewadsb-tools/readsb",
    ] {
        let (result, console) = parse(&[argv0], plain_env());
        assert_eq!(
            stderr_of(&console),
            format!("invoked by: {argv0}\n[<timestamp>] viewadsb starting up.\n{VERSION_STRING}\n")
        );
        let config = parsed(result).expect("the command line parsed");
        assert_eq!(config.personality, Personality::Viewadsb);
        assert!(config.decode.viewadsb);
        assert!(config.net.net);
        assert!(config.net.net_only);
        assert!(config.decode.interactive);
        assert!(config.decode.quiet);
        assert_eq!(config.net.net_connector_delay, 5_000);
        assert_eq!(config.device.sdr_type, SdrType::None);
        // The default connector is activated by `after_parse`, not here.
        assert_eq!(config.net.net_connectors, Vec::new());
    }
}

#[test]
fn viewadsb_options_override_the_preset() {
    let (result, _) = parse(&["viewadsb", "--no-interactive"], plain_env());
    let config = parsed(result).expect("the command line parsed");
    assert!(!config.decode.interactive);
    assert!(!config.decode.quiet);
    let (result, _) = parse(
        &["viewadsb", "--net-connector=10.0.0.1,1,raw_in"],
        plain_env(),
    );
    assert_eq!(
        parsed(result)
            .expect("the command line parsed")
            .net
            .net_connectors
            .len(),
        1
    );
}

#[test]
fn a_failed_parse_prints_the_error_and_the_permuted_command_line_and_exits_1() {
    let (result, console) = parse(&["readsb", "stray", "--net"], plain_env());
    assert!(matches!(result, CommandLine::Exit(1)));
    assert_eq!(
        stderr_of(&console),
        "Error parsing the given command line parameters, check readsb --usage and readsb --help for valid parameters.\n\
         invoked by: readsb --net stray\n"
    );
}

#[test]
fn posixly_correct_stops_the_scan_at_the_first_non_option_and_keeps_the_order() {
    let env = ParseEnv {
        posixly_correct: PosixlyCorrect::Set,
    };
    let (result, console) = parse(&["readsb", "stray", "--net"], env);
    assert!(matches!(result, CommandLine::Exit(1)));
    assert_eq!(
        stderr_of(&console),
        "Error parsing the given command line parameters, check readsb --usage and readsb --help for valid parameters.\n\
         invoked by: readsb stray --net\n"
    );
}

#[test]
fn an_option_that_edits_its_own_argument_shows_in_the_command_line() {
    let (result, console) = parse(&["readsb", "--filter-DF", "11,17", "stray"], plain_env());
    assert!(matches!(result, CommandLine::Exit(1)));
    assert_eq!(
        stderr_of(&console),
        "filter-DF: 11\n\
         Error parsing the given command line parameters, check readsb --usage and readsb --help for valid parameters.\n\
         invoked by: readsb --filter-DF 11 stray\n"
    );
}

#[test]
fn a_getopt_error_gets_its_own_lines_before_the_error_lines() {
    let (result, console) = parse(&["readsb", "--bogus"], plain_env());
    assert!(matches!(result, CommandLine::Exit(1)));
    let stderr = stderr_of(&console);
    assert!(
        stderr.starts_with("readsb: unrecognized option '--bogus'\nTry `readsb --help' or `readsb --usage' for more information.\n"),
        "{stderr}"
    );
    assert!(stderr.ends_with("invoked by: readsb --bogus\n"), "{stderr}");
}

#[test]
fn help_usage_and_version_exit_without_the_error_or_the_starting_up_lines() {
    let (result, console) = parse(&["readsb", "--help"], plain_env());
    assert!(matches!(result, CommandLine::Exit(0)));
    assert!(console.out.starts_with(b"Usage: readsb "));
    assert_eq!(console.err, b"");

    let (result, console) = parse(&["readsb", "--usage"], plain_env());
    assert!(matches!(result, CommandLine::Exit(0)));
    assert!(console.out.starts_with(b"Usage: readsb "));

    let (result, console) = parse(&["readsb", "--version"], plain_env());
    assert!(matches!(result, CommandLine::Exit(0)));
    assert_eq!(stderr_of(&console), format!("{VERSION_STRING}\n"));

    let (result, console) = parse(&["readsb", "--help", "extra"], plain_env());
    assert!(matches!(result, CommandLine::Exit(1)));
    assert_ne!(console.out, b"");
    assert_eq!(console.err, b"");
}

#[test]
fn an_option_that_exits_stops_the_parse_with_no_tail() {
    let (result, console) = parse(&["readsb", "--write-state-every=30"], plain_env());
    assert!(matches!(result, CommandLine::Exit(1)));
    assert_eq!(
        stderr_of(&console),
        "ERROR: --write-state-every less than 60 seconds (specified: 30)\n"
    );
}

#[test]
fn snip_stops_the_parse_with_its_level_and_no_tail() {
    let (result, console) = parse(&["readsb", "--net", "--snip=5", "--bogus"], plain_env());
    assert!(matches!(result, CommandLine::Snip(5)));
    assert_eq!(console.err, b"");
}

#[test]
fn the_process_environment_reads_posixly_correct() {
    let expected = if std::env::var_os("POSIXLY_CORRECT").is_some() {
        PosixlyCorrect::Set
    } else {
        PosixlyCorrect::Unset
    };
    assert_eq!(ParseEnv::from_process().posixly_correct, expected);
}

// ---------------------------------------------------------------------------------------------
// Both stages together
// ---------------------------------------------------------------------------------------------

#[test]
fn both_stages_derive_the_values_from_the_parsed_options() {
    let (outcome, stderr) = run(&[
        "readsb",
        "--net",
        "--lat=45.123456",
        "--lon=270",
        "--json-location-accuracy=3",
        "--write-json=/j",
        "--write-globe-history=/g",
        "--heatmap=5",
        "--devel=traceLast,130",
        "--json-trace-interval=1",
    ]);
    let Run::Done(config) = outcome else {
        panic!("expected a configuration, stderr: {stderr}");
    };
    assert_eq!(config.receiver.f_user_lat.to_bits(), 45.1_f64.to_bits());
    assert_eq!(config.receiver.f_user_lon.to_bits(), (-90.0_f64).to_bits());
    assert_eq!(config.json.json_reliable, 1);
    assert!(config.json.outline_json);
    assert_eq!(config.debug.trace_last_max, 132);
    assert_eq!(config.globe.trace_chunk_points, 256);
    assert_eq!(config.host.num_procs, 6);
    assert!(stderr.contains(
        "Using lat: 45.100000, lon: -90.000000 (location accuracy: rounded to 1 decimal)\n"
    ));
}

#[test]
fn both_stages_stop_where_c_stops() {
    let (outcome, stderr) = run(&["readsb"]);
    assert!(matches!(outcome, Run::Exit(1)));
    assert!(stderr.ends_with(NOTHING_SELECTED), "{stderr}");
    let (outcome, _) = run(&["readsb", "--net-connector=1.2.3.4,30005,beast_in"]);
    assert!(matches!(outcome, Run::Exit(1)));
    let (outcome, _) = run(&["viewadsb"]);
    let Run::Done(config) = outcome else {
        panic!("viewadsb should run");
    };
    assert_eq!(config.net.net_connectors.len(), 1);
}

// ---------------------------------------------------------------------------------------------
// Differential tests against the C reference
// ---------------------------------------------------------------------------------------------

macro_rules! harness_or_skip {
    () => {
        match Harness::from_env() {
            Ok(harness) => harness,
            Err(err) => {
                eprintln!(
                    "skipping: OXIDE1090_READSB_HARNESS is not usable ({err}); \
                     enter the Nix dev shell (`direnv allow` / `nix develop`) to run this test"
                );
                return Ok(());
            }
        }
    };
}

/// Runs every vector (each a full `argv`, `argv[0]` first) and returns the mismatches and the
/// number of known gaps.
fn collect(harness: &Harness, vectors: &[Vec<String>]) -> Result<(Vec<String>, usize), String> {
    let mut mismatches = Vec::new();
    let mut gaps = 0_usize;
    for vector in vectors {
        let argv: Vec<&str> = vector.iter().map(String::as_str).collect();
        match compare(harness, &argv)? {
            Verdict::Match => {}
            Verdict::KnownGap => gaps += 1,
            Verdict::Mismatch(text) => mismatches.push(text),
        }
    }
    Ok((mismatches, gaps))
}

/// Runs the vectors, reports the counts, and returns the verdict from the calling test.
macro_rules! run_vectors {
    ($name:expr, $harness:expr, $vectors:expr) => {{
        let (mismatches, gaps) = collect(&$harness, &$vectors)?;
        eprintln!(
            "differential {}: {} vectors, {} mismatches, {} known gaps",
            $name,
            $vectors.len(),
            mismatches.len(),
            gaps
        );
        if mismatches.is_empty() {
            Ok(())
        } else {
            let shown: Vec<&str> = mismatches.iter().take(8).map(String::as_str).collect();
            Err(format!(
                "{} of {} vectors differ:\n{}",
                mismatches.len(),
                $vectors.len(),
                shown.join("\n")
            ))
        }
    }};
}

fn vector(argv0: &str, args: &[&str]) -> Vec<String> {
    let mut vector = vec![argv0.to_owned()];
    vector.extend(args.iter().map(|arg| (*arg).to_owned()));
    vector
}

fn readsb(args: &[&str]) -> Vec<String> {
    vector("readsb", args)
}

const LATITUDES: &[&str] = &[
    "0",
    "45.5",
    "-45.123456789",
    "90",
    "-90",
    "91",
    "-91",
    "nan",
    "-nan",
    "inf",
    "0.0078125",
    "1e-7",
    "0x10",
    "abc",
    "",
    " 5",
    "89.999999999",
    "-0.0",
];

const LONGITUDES: &[&str] = &[
    "0",
    "10.5",
    "180",
    "181",
    "270",
    "360",
    "361",
    "-180",
    "-181",
    "nan",
    "-nan",
    "-0.0",
    "0.0078125",
    "123.456789",
];

const ACCURACIES: &[&str] = &["0", "1", "2", "3", "4", "5", "7", "-1", "127", "200", "abc"];

#[test]
fn differential_location() -> Result<(), String> {
    let harness = harness_or_skip!();
    let mut vectors = Vec::new();
    for lat in LATITUDES {
        for lon in LONGITUDES {
            vectors.push(readsb(&[
                "--net",
                &format!("--lat={lat}"),
                &format!("--lon={lon}"),
            ]));
        }
    }
    let pairs = [
        ("12.3456", "7.891"),
        ("2.5", "3.5"),
        ("-2.5", "-3.5"),
        ("-0.4", "0.2"),
        ("45.5", "270"),
        ("0.005", "0.015"),
        ("nan", "1"),
        ("33.33333333", "-117.99999999"),
    ];
    for (lat, lon) in pairs {
        for accuracy in ACCURACIES {
            for json_dir in [false, true] {
                let mut args = vec![
                    "--net".to_owned(),
                    format!("--lat={lat}"),
                    format!("--lon={lon}"),
                    format!("--json-location-accuracy={accuracy}"),
                ];
                if json_dir {
                    args.push("--write-json=/nonexistent/j".to_owned());
                }
                let refs: Vec<&str> = args.iter().map(String::as_str).collect();
                vectors.push(readsb(&refs));
            }
        }
    }
    for accuracy in ACCURACIES {
        vectors.push(readsb(&[
            "--net",
            &format!("--json-location-accuracy={accuracy}"),
        ]));
        vectors.push(readsb(&[
            "--net",
            &format!("--json-location-accuracy={accuracy}"),
            "--write-json=/j",
        ]));
    }
    // Only one coordinate, and the strings that INVALID prints.
    vectors.push(readsb(&["--net", "--lat=91"]));
    vectors.push(readsb(&["--net", "--lon=400"]));
    vectors.push(readsb(&["--net", "--lat=0x5G", "--lon=1e400"]));
    vectors.push(readsb(&["--net", "--lat=1", "--lat=999", "--lon=2"]));
    vectors.push(readsb(&["--net", "--lat=999", "--lat=1", "--lon=2"]));
    run_vectors!("location", harness, vectors)
}

const RANGES: &[&str] = &[
    "0",
    "1",
    "100",
    "450",
    "799.99999",
    "800",
    "800.00001",
    "1e30",
    "nan",
    "inf",
    "-5",
    "abc",
];
const RELIABLES: &[&str] = &["-5", "-1", "0", "1", "2", "3", "4", "5", "abc"];
const PERSISTENCES: &[&str] = &["-3", "0", "1", "2", "4", "5", "100", "abc"];

#[test]
fn differential_reliability_and_persistence() -> Result<(), String> {
    let harness = harness_or_skip!();
    let mut vectors = Vec::new();
    for range in RANGES {
        for located in [false, true] {
            let location: &[&str] = if located {
                &["--lat=10.5", "--lon=20.5"]
            } else {
                &[]
            };
            let mut base_args = vec!["--net", "--max-range"];
            base_args.push(range);
            base_args.extend_from_slice(location);
            vectors.push(readsb(&base_args));
            for reliable in RELIABLES {
                for persistence in PERSISTENCES {
                    let mut args = base_args.clone();
                    let reliable = format!("--json-reliable={reliable}");
                    let persistence = format!("--position-persistence={persistence}");
                    args.push(&reliable);
                    args.push(&persistence);
                    vectors.push(readsb(&args));
                }
            }
        }
    }
    run_vectors!("reliability and persistence", harness, vectors)
}

#[test]
fn differential_traces() -> Result<(), String> {
    let harness = harness_or_skip!();
    let switches = [
        "--write-json-globe-index",
        "--write-globe-history=/nonexistent/g",
        "--heatmap=5",
        "--heatmap-dir=/nonexistent/h",
        "--trace-focus=abcdef",
    ];
    let trace_last = [
        None,
        Some("130"),
        Some("-4"),
        Some("0"),
        Some("3"),
        Some("5"),
        Some("2147483646"),
        Some("2147483647"),
    ];
    let intervals = [
        None,
        Some("-5"),
        Some("0"),
        Some("0.0004"),
        Some("0.001"),
        Some("1"),
        Some("3.999"),
        Some("4"),
        Some("30"),
        Some("1e30"),
        Some("nan"),
    ];
    let mut vectors = Vec::new();
    for subset in 0..(1_u32 << switches.len()) {
        let chosen: Vec<&str> = switches
            .iter()
            .enumerate()
            .filter(|(index, _)| subset & (1 << index) != 0)
            .map(|(_, switch)| *switch)
            .collect();
        for last in trace_last {
            let mut args = vec!["--net"];
            args.extend_from_slice(&chosen);
            let devel = last.map(|value| format!("--devel=traceLast,{value}"));
            if let Some(devel) = &devel {
                args.push(devel);
            }
            vectors.push(readsb(&args));
        }
        for interval in intervals {
            for verbose in [false, true] {
                let mut args = vec!["--net"];
                args.extend_from_slice(&chosen);
                let interval = interval.map(|value| format!("--json-trace-interval={value}"));
                if let Some(interval) = &interval {
                    args.push(interval);
                }
                if verbose {
                    args.push("--debug=v");
                }
                vectors.push(readsb(&args));
            }
        }
    }
    vectors.push(readsb(&["--write-json-globe-index"]));
    vectors.push(readsb(&["--write-globe-history=/g"]));
    vectors.push(readsb(&["--heatmap=5", "--debug=v"]));
    run_vectors!("traces", harness, vectors)
}

const FLUSH_SIZES: &[&str] = &[
    "-5",
    "0",
    "749",
    "750",
    "751",
    "1280",
    "4000",
    "1000000",
    "2000000000",
    "2147483647",
    "abc",
];
const FLUSH_INTERVALS: &[&str] = &["-1", "0", "0.001", "0.05", "0.051", "0.5", "0.501", "10"];
const DEVICES: &[Option<&str>] = &[
    None,
    Some("none"),
    Some("ifile"),
    Some("modesbeast"),
    Some("gnshulc"),
];

fn with_device(device: Option<&str>, args: &[&str]) -> Vec<String> {
    let mut command = vec!["readsb".to_owned()];
    if let Some(device) = device {
        command.push(format!("--device-type={device}"));
    }
    command.extend(args.iter().map(|arg| (*arg).to_owned()));
    command
}

#[test]
fn differential_network_clamps() -> Result<(), String> {
    let harness = harness_or_skip!();
    let mut vectors = Vec::new();
    for device in DEVICES {
        for size in FLUSH_SIZES {
            for interval in FLUSH_INTERVALS {
                vectors.push(with_device(
                    *device,
                    &[
                        "--net",
                        &format!("--net-ro-size={size}"),
                        &format!("--net-ro-interval={interval}"),
                    ],
                ));
            }
        }
        for reduce in ["-1", "0", "0.2", "5", "100"] {
            for interval in ["0.05", "0.3", "20"] {
                vectors.push(with_device(
                    *device,
                    &[
                        "--net",
                        &format!("--net-ro-interval-beast-reduce={reduce}"),
                        &format!("--net-ro-interval={interval}"),
                    ],
                ));
            }
        }
        for buffer in ["-3", "0", "1", "6", "7", "8", "100", "2147483647", "abc"] {
            for size in ["0", "1280", "10000", "2000000000"] {
                vectors.push(with_device(
                    *device,
                    &[
                        "--net",
                        &format!("--net-buffer={buffer}"),
                        &format!("--net-ro-size={size}"),
                    ],
                ));
            }
        }
        for delay in [
            "-1", "0", "0.049", "0.05", "0.051", "1", "15", "599.9", "600", "600.001", "1e9",
            "nan", "abc",
        ] {
            vectors.push(with_device(
                *device,
                &["--net", &format!("--net-connector-delay={delay}")],
            ));
            vectors.push(vector(
                "viewadsb",
                &[&format!("--net-connector-delay={delay}")],
            ));
        }
    }
    run_vectors!("network clamps", harness, vectors)
}

#[test]
fn differential_modes() -> Result<(), String> {
    let harness = harness_or_skip!();
    let network_options: &[&[&str]] = &[
        &[],
        &["--net"],
        &["--net-only"],
        &["--net", "--net-only"],
        &["--net-connector=1.2.3.4,30005,beast_in"],
        &["--net-api-port=0"],
        &["--net-api-port=8080", "--net"],
        &["--net-bo-port=30005"],
        &["--net-receiver-id"],
        &["--dump-beast=/d"],
    ];
    let mut vectors = Vec::new();
    for device in DEVICES {
        for options in network_options {
            vectors.push(with_device(*device, options));
            let mut reversed = options.to_vec();
            reversed.reverse();
            vectors.push(with_device(*device, &reversed));
            let mut with_stray = options.to_vec();
            with_stray.insert(0, "stray");
            vectors.push(with_device(*device, &with_stray));
        }
    }
    for options in network_options {
        for argv0 in [
            "viewadsb",
            "/usr/bin/oxide1090-viewadsb",
            "/x/viewadsb/readsb",
        ] {
            vectors.push(vector(argv0, options));
        }
    }
    run_vectors!("modes", harness, vectors)
}

const GAINS: &[&str] = &[
    "auto",
    "AUTO",
    "auto-verbose",
    "Auto-Verbose,1,2,3,4",
    "autoxyz",
    "auto,5",
    "auto,,,",
    "10",
    "49.6",
    "-3.9",
    "0",
    "nan",
    "-nan",
    "inf",
    "-inf",
    "1e30",
    "-1e30",
    "abc",
    "",
    "0x10",
    ".5",
    "1e1",
    " 12",
    "12.5 ",
    "999999999999",
    "214748364.8",
    "214748364.7",
    "-214748364.8",
    "-214748364.9",
    "xauto",
    "aut",
];

#[test]
fn differential_gain() -> Result<(), String> {
    let harness = harness_or_skip!();
    let mut vectors = Vec::new();
    for device in DEVICES {
        for gain in GAINS {
            vectors.push(with_device(*device, &["--net", &format!("--gain={gain}")]));
            vectors.push(with_device(*device, &["--net", "--gain", gain]));
        }
        vectors.push(with_device(
            *device,
            &["--net", "--gain=auto", "--gain=12.5"],
        ));
        vectors.push(with_device(
            *device,
            &["--net", "--gain=12.5", "--gain=auto"],
        ));
        vectors.push(with_device(*device, &["--net", "--gain"]));
        vectors.push(with_device(*device, &["--net", "--gain=1", "stray"]));
    }
    run_vectors!("gain", harness, vectors)
}

#[test]
fn differential_viewadsb() -> Result<(), String> {
    let harness = harness_or_skip!();
    let option_sets: &[&[&str]] = &[
        &[],
        &["--net-connector=1.2.3.4,30005,beast_in"],
        &[
            "--net-connector=1.2.3.4,30005,beast_in",
            "--net-connector=5.6.7.8,30006,raw_in",
        ],
        &["--net-connector=silent_fail"],
        &["--net-connector=a,b"],
        &["--net-connector=uuid=x,9.9.9.9,1,beast_in,8.8.8.8,2"],
        &["--no-interactive"],
        &["--interactive"],
        &["--quiet"],
        &["--lat=45", "--lon=-90"],
        &["--lat=91"],
        &["--show-only=abc"],
        &["--show-only=abc", "--no-interactive"],
        &["--debug=v"],
        &["--debug=b"],
        &["--max-range=0"],
        &["--interactive-ttl=5"],
        &["--filter-DF=11,17"],
        &["--snip=5"],
        &["--device-type=ifile"],
        &["--help"],
        &["--usage"],
        &["--version"],
        &["-V"],
        &["--help", "extra"],
        &["stray"],
        &["--bogus"],
    ];
    let mut vectors = Vec::new();
    for argv0 in [
        "viewadsb",
        "/usr/bin/viewadsb",
        "/usr/bin/oxide1090-viewadsb",
        "/home/viewadsb/bin/readsb",
        "viewadsbX",
    ] {
        for options in option_sets {
            vectors.push(vector(argv0, options));
        }
    }
    run_vectors!("viewadsb", harness, vectors)
}

const THRESHOLDS: &[&str] = &["-5", "0", "39", "40", "58", "100", "400", "401", "abc"];

#[test]
fn differential_decoding_flags() -> Result<(), String> {
    let harness = harness_or_skip!();
    let mut vectors = Vec::new();
    for threshold in THRESHOLDS {
        vectors.push(readsb(&[
            "--net",
            &format!("--preamble-threshold={threshold}"),
        ]));
    }
    let flag_sets: &[&[&str]] = &[
        &["--modeac"],
        &["--modeac-auto"],
        &["--modeac", "--modeac-auto"],
        &["--modeac-auto", "--modeac"],
        &["--quiet"],
        &["--interactive"],
        &["--interactive", "--no-interactive"],
        &["--quiet", "--no-interactive"],
        &["--show-only=abc"],
        &["--process-only=abc"],
        &["--debug=b"],
        &["--debug=v"],
        &["--debug=bv"],
        &["--cpr-focus=1"],
        &["--leg-focus=1"],
        &["--trace-focus=1", "--quiet"],
        &["--device-type=modesbeast", "--beast-modeac"],
        &[
            "--device-type=modesbeast",
            "--beast-modeac",
            "--modeac-auto",
        ],
        &["--device-type=gnshulc", "--quiet"],
        &["--sdr-buffer-size=0"],
        &["--sdr-buffer-size=1"],
        &["--sdr-buffer-size=3"],
        &["--sdr-buffer-size=-1"],
        &["--sdr-buffer-size=4194304"],
        &["--sdr-buffer-size=abc"],
        &["--jaero-timeout=0"],
        &["--jaero-timeout=33"],
        &["--jaero-timeout=1e30"],
        &["--jaero-timeout=-1e30"],
        &["--jaero-timeout=nan"],
        &["--decode-threads=0"],
        &["--decode-threads=4"],
        &["--net-api-port=80"],
        &["--net-api-port=80", "--net-bo-port=1"],
        &["--db-file=tar1090"],
    ];
    for flags in flag_sets {
        let mut args = vec!["--net"];
        args.extend_from_slice(flags);
        vectors.push(readsb(&args));
        let mut quiet_less = flags.to_vec();
        quiet_less.insert(0, "--net-only");
        vectors.push(readsb(&quiet_less));
        vectors.push(vector("viewadsb", flags));
    }
    run_vectors!("decoding flags", harness, vectors)
}

#[test]
fn differential_command_line_endings() -> Result<(), String> {
    let harness = harness_or_skip!();
    let vectors = vec![
        readsb(&[]),
        readsb(&["--help"]),
        readsb(&["--usage"]),
        readsb(&["--version"]),
        readsb(&["-V"]),
        readsb(&["-?"]),
        readsb(&["--help", "--net"]),
        readsb(&["--net", "--help"]),
        readsb(&["--net", "--version"]),
        readsb(&["stray"]),
        readsb(&["stray", "--net"]),
        readsb(&["--net", "stray", "--lat=1", "more"]),
        readsb(&["--net", "--"]),
        readsb(&["--net", "--", "--lat=1"]),
        readsb(&["--net", "--bogus"]),
        readsb(&["--bogus", "--net"]),
        readsb(&["--n"]),
        readsb(&["--net", "--lat"]),
        readsb(&["--filter-DF=11,17", "--net"]),
        readsb(&["--filter-DF", "11,17", "stray"]),
        readsb(&["--net", "--filter-DF=17,11,bad", "--bogus"]),
        readsb(&["--net", "--write-state-every=30"]),
        readsb(&["--net", "--write-state-every=59"]),
        readsb(&["--net", "--snip=5"]),
        readsb(&["--snip", "0"]),
        readsb(&["--net", "--snip=5", "--bogus"]),
        readsb(&["--net-connector=1.2.3.4"]),
        readsb(&["--net-connector=1.2.3.4,0,beast_in"]),
        readsb(&["--net-connector=1.2.3.4,30005,nope"]),
        readsb(&["--device-type=rtlsdr"]),
        readsb(&["--net", "--gain=auto", "--bogus"]),
        readsb(&["--net", "--heatmap=5", "--bogus"]),
        readsb(&["--net", "--lat=1", "--lon=2", "--debug=v"]),
        readsb(&["--net", "--debug=xv"]),
        readsb(&["--net", "--uuid-file=/nonexistent/uuid"]),
        readsb(&["--net", "--uuid=0123456789abcdef"]),
        vector("", &["--net"]),
        vector("./readsb", &["--net"]),
        vector("/a/b/c/readsb", &["--help"]),
    ];
    run_vectors!("command line endings", harness, vectors)
}

#[test]
fn differential_posixly_correct() -> Result<(), String> {
    let harness = harness_or_skip!();
    let vectors = [
        readsb(&["stray", "--net"]),
        readsb(&["--net", "stray", "--lat=1"]),
        readsb(&["--net", "--lat=1"]),
        readsb(&["--net", "--", "--lat=1"]),
        readsb(&["--lat=1", "stray", "--net", "--bogus"]),
    ];
    let mut mismatches = Vec::new();
    for vector in &vectors {
        let argv: Vec<&str> = vector.iter().map(String::as_str).collect();
        if let Verdict::Mismatch(text) =
            after_diff::compare_posixly(&harness, &argv, PosixlyCorrect::Set)?
        {
            mismatches.push(text);
        }
    }
    eprintln!(
        "differential posixly correct: {} vectors, {} mismatches",
        vectors.len(),
        mismatches.len()
    );
    if mismatches.is_empty() {
        Ok(())
    } else {
        Err(mismatches.join("\n"))
    }
}
