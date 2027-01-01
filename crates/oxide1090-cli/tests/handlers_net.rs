// Copyright (C) 2026 Fred Clausen
// SPDX-License-Identifier: GPL-3.0-or-later

//! The `Network options` handlers, `--net-connector`, `--uuid`, `--uuid-file`, `--device-type`, and
//! the Beast and `ifile` device options (`parse_opt`), two ways.
//!
//! - Unit tests: what each option stores, how it repeats, and what it prints, checked against the C
//!   source.
//! - Differential tests: fixed lists of argument vectors run through the C reference's real option
//!   parsing (`config_dump` with `HARNESS_STAGE=parse`) and through `argp_parse` driving
//!   `parse_opt`; exit status, the dump, the parse-time messages, and the permuted `argv` must all
//!   agree (see `support/parse_diff.rs`). Skipped, not failed, when `OXIDE1090_READSB_HARNESS` is
//!   unset; the skip is reported with `eprintln!`, which test code may do.
//!
//! No failing vector follows `--write-json-globe-index`: the reference crashes there (recorded gap).

mod support;

#[path = "support/parse_diff.rs"]
mod parse_diff;

use std::fs;
use std::path::PathBuf;

use oxide1090_cli::{
    ArgpOutcome, BufferConsole, Config, Getopt, HandlerResult, HostLimits, IfileFormat,
    NetConnector, OptionKey, Ordering as ScanOrdering, Personality, READSB_OPTIONS, SdrType,
    parse_opt,
};
use oxide1090_difftest::Harness;

use parse_diff::{RustRun, compare, run_rust};

/// Parses `options` as `argv[0]` `program` would.
fn parse_as(program: &str, options: &[&str]) -> RustRun {
    let mut command = vec![program.as_bytes().to_vec()];
    command.extend(options.iter().map(|option| option.as_bytes().to_vec()));
    run_rust(&command)
}

fn parse(args: &[&str]) -> RustRun {
    parse_as("readsb", args)
}

fn stderr(run: &RustRun) -> String {
    String::from_utf8_lossy(&run.console.err).into_owned()
}

/// Parses `args`, asserting that C would accept them and print nothing.
fn parsed_quietly(args: &[&str]) -> Config {
    let run = parse(args);
    assert_eq!(run.outcome, ArgpOutcome::Parsed, "{args:?}");
    assert_eq!(stderr(&run), "", "{args:?}");
    run.config
}

fn defaults() -> Config {
    parse(&[]).config
}

fn bytes(text: &str) -> Vec<u8> {
    text.as_bytes().to_vec()
}

// ---------------------------------------------------------------------------------------------
// Dispatch
// ---------------------------------------------------------------------------------------------

/// The keys of the rows under the `Network options:` header of the readsb table.
fn network_group_keys() -> Vec<OptionKey> {
    let mut keys = Vec::new();
    let mut inside = false;
    for row in READSB_OPTIONS {
        match (row.name, row.doc) {
            (None, Some(doc)) => inside = doc == "Network options:",
            (Some(_), _) if inside => keys.extend(row.key),
            _ => {}
        }
    }
    keys
}

fn handle(key: OptionKey, arg: &str) -> HandlerResult {
    let mut config = Config::defaults(
        Personality::Readsb,
        &HostLimits::detect(),
        &mut BufferConsole::default(),
    );
    let mut getopt = Getopt::new(vec![b"readsb".to_vec()], ScanOrdering::Permute);
    parse_opt(
        key,
        Some(arg.as_bytes()),
        &mut config,
        &mut getopt,
        &mut BufferConsole::default(),
    )
}

#[test]
fn every_network_group_key_is_handled() {
    let keys = network_group_keys();
    assert_eq!(keys.len(), 50, "the Network group has 50 rows");
    for key in keys {
        let result = handle(key, "a,1,beast_in");
        assert_eq!(result, HandlerResult::Continue, "{key:?}");
    }
}

#[test]
fn device_keys_are_handled_and_the_options_need_a_type_first() {
    assert_eq!(
        handle(OptionKey::DeviceType, "ifile"),
        HandlerResult::Continue
    );
    assert_eq!(handle(OptionKey::DeviceType, "x"), HandlerResult::Unknown);
    for key in [
        OptionKey::BeastSerial,
        OptionKey::BeastBaudrate,
        OptionKey::BeastDF1117,
        OptionKey::BeastDF045,
        OptionKey::BeastMlatTimeOff,
        OptionKey::BeastCrcOff,
        OptionKey::BeastFecOff,
        OptionKey::BeastModeAc,
        OptionKey::IfileName,
        OptionKey::IfileFormat,
        OptionKey::IfileThrottle,
    ] {
        assert_eq!(
            handle(key, "x"),
            HandlerResult::Unknown,
            "{key:?} needs a type"
        );
    }
}

// ---------------------------------------------------------------------------------------------
// Listen-port options and the other strings
// ---------------------------------------------------------------------------------------------

/// A string option and the field it stores into.
type StringCase = (&'static str, fn(&Config) -> Option<&[u8]>);

fn string_cases() -> Vec<StringCase> {
    vec![
        ("--net-uat-replay-port", |c| {
            c.net.net_output_uat_replay_ports.as_deref()
        }),
        ("--net-uat-in-port", |c| {
            c.net.net_input_uat_ports.as_deref()
        }),
        ("--net-ro-port", |c| c.net.net_output_raw_ports.as_deref()),
        ("--net-ri-port", |c| c.net.net_input_raw_ports.as_deref()),
        ("--net-bo-port", |c| c.net.net_output_beast_ports.as_deref()),
        ("--net-bi-port", |c| c.net.net_input_beast_ports.as_deref()),
        ("--net-kinetic-port", |c| {
            c.net.net_output_kinetic_ports.as_deref()
        }),
        ("--net-kinetic-filter-category", |c| {
            c.net.net_kinetic_filter_category.as_deref()
        }),
        ("--net-kinetic-filter-hexcode", |c| {
            c.net.net_kinetic_filter_hexcode.as_deref()
        }),
        ("--net-asterix-out-port", |c| {
            c.net.net_output_asterix_ports.as_deref()
        }),
        ("--net-asterix-in-port", |c| {
            c.net.net_input_asterix_ports.as_deref()
        }),
        ("--net-beast-reduce-out-port", |c| {
            c.net.net_output_beast_reduce_ports.as_deref()
        }),
        ("--net-bind-address", |c| c.net.net_bind_address.as_deref()),
        ("--net-sbs-port", |c| c.net.net_output_sbs_ports.as_deref()),
        ("--net-sbs-in-port", |c| {
            c.net.net_input_sbs_ports.as_deref()
        }),
        ("--net-json-port", |c| {
            c.net.net_output_json_ports.as_deref()
        }),
        ("--net-api-port", |c| c.net.net_output_api_ports.as_deref()),
        ("--net-sbs-jaero-port", |c| {
            c.net.net_output_jaero_ports.as_deref()
        }),
        ("--net-sbs-jaero-in-port", |c| {
            c.net.net_input_jaero_ports.as_deref()
        }),
        ("--net-vrs-port", |c| c.net.net_output_vrs_ports.as_deref()),
        ("--net-garbage", |c| c.net.garbage_ports.as_deref()),
    ]
}

#[test]
fn every_string_option_stores_its_argument_unchanged_and_a_repeat_replaces_it() {
    let before = defaults();
    for (option, field) in string_cases() {
        let config = parsed_quietly(&[&format!("{option}=30005,30006")]);
        assert_eq!(field(&config), Some(&b"30005,30006"[..]), "{option}");
        let config = parsed_quietly(&[option, "a b"]);
        assert_eq!(field(&config), Some(&b"a b"[..]), "{option}");
        let config = parsed_quietly(&[&format!("{option}=1"), &format!("{option}=")]);
        assert_eq!(field(&config), Some(&b""[..]), "{option} repeated");
        let config = parsed_quietly(&[&format!("{option}=1"), &format!("{option}=2")]);
        assert_eq!(field(&config), Some(&b"2"[..]), "{option} repeated");
        assert_ne!(field(&config), field(&before), "{option}");
    }
}

#[test]
fn only_the_api_port_forces_the_api_on_even_for_zero() {
    assert!(!defaults().api.api);
    assert!(parsed_quietly(&["--net-api-port=0"]).api.api);
    assert!(parsed_quietly(&["--net-api-port="]).api.api);
    for (option, _) in string_cases() {
        if option != "--net-api-port" {
            assert!(
                !parsed_quietly(&[&format!("{option}=1")]).api.api,
                "{option}"
            );
        }
    }
}

#[test]
fn net_garbage_sets_a_port_string_and_nothing_else() {
    let mut expected = defaults();
    expected.net.garbage_ports = Some(bytes("0"));
    assert_eq!(parsed_quietly(&["--net-garbage=0"]), expected);
    expected.net.garbage_ports = Some(bytes(""));
    assert_eq!(parsed_quietly(&["--net-garbage="]), expected);
}

// ---------------------------------------------------------------------------------------------
// Flags
// ---------------------------------------------------------------------------------------------

/// A flag and what must hold once it is applied.
type FlagCase = (&'static str, fn(&Config) -> bool);

#[test]
fn every_network_flag_sets_its_field_and_prints_nothing() {
    let cases: &[FlagCase] = &[
        ("--net", |c| c.net.net),
        ("--net-only", |c| c.net.net),
        ("--net-kinetic-forward-mlat", |c| c.net.forward_mlat_kinetic),
        ("--net-asterix-reduce", |c| c.net.asterix_reduce),
        ("--net-beast-reduce-optimize-for-mlat", |c| {
            c.net.beast_reduce_optimize_mlat
        }),
        ("--net-sbs-reduce", |c| c.net.sbs_reduce),
        ("--net-json-port-include-noposition", |c| {
            c.net.net_output_json_include_nopos
        }),
        ("--net-json-port-wind-triggered", |c| {
            c.net.net_output_json_wind_triggered
        }),
        ("--tar1090-use-api", |c| c.net.tar1090_use_api),
        ("--net-verbatim", |c| c.net.net_verbatim),
        ("--net-receiver-id", |c| c.net.net_receiver_id),
        ("--net-ingest", |c| c.net.net_ingest),
    ];
    let before = defaults();
    for (option, applied) in cases {
        assert!(!applied(&before), "{option} is already applied by default");
        assert!(applied(&parsed_quietly(&[option])), "{option}");
        assert!(
            applied(&parsed_quietly(&[option, option])),
            "{option} twice"
        );
    }
}

#[test]
fn net_only_does_not_set_the_derived_net_only_field() {
    let config = parsed_quietly(&["--net-only"]);
    assert!(config.net.net);
    assert!(!config.net.net_only);
}

#[test]
fn net_receiver_id_also_sets_ping_and_automatic_tcp_buffers() {
    let before = defaults();
    assert!(!before.net.ping);
    assert!(before.net.tcp_buffers_auto, "the default already has it on");
    let config = parsed_quietly(&["--net-receiver-id"]);
    assert!(config.net.net_receiver_id && config.net.ping && config.net.tcp_buffers_auto);
}

// ---------------------------------------------------------------------------------------------
// Numbers
// ---------------------------------------------------------------------------------------------

#[test]
fn plain_integer_options_use_atoi() {
    assert_eq!(
        parsed_quietly(&["--net-ro-size=8192"])
            .net
            .net_output_flush_size,
        8192
    );
    assert_eq!(
        parsed_quietly(&["--net-ro-size=abc"])
            .net
            .net_output_flush_size,
        0
    );
    assert_eq!(
        parsed_quietly(&["--net-ro-size=0x10"])
            .net
            .net_output_flush_size,
        0,
        "atoi reads base 10 only"
    );
    assert_eq!(parsed_quietly(&["--net-buffer=3"]).net.net_sndbuf_size, 3);
    assert_eq!(parsed_quietly(&["--net-buffer=-2"]).net.net_sndbuf_size, -2);
    assert_eq!(
        parsed_quietly(&["--net-buffer=4294967297"])
            .net
            .net_sndbuf_size,
        1,
        "atoi is (int) strtol: the long is cut to its low 32 bits"
    );
}

#[test]
fn decode_threads_is_at_least_one() {
    assert_eq!(defaults().decode.decode_threads, 1);
    for (arg, expected) in [("2", 2), ("0", 1), ("-4", 1), ("abc", 1), ("100", 100)] {
        assert_eq!(
            parsed_quietly(&[&format!("--decode-threads={arg}")])
                .decode
                .decode_threads,
            expected,
            "{arg}"
        );
    }
}

#[test]
fn sdr_buffer_size_is_kibibytes_wrapped_into_unsigned_32_bits() {
    let size = |arg: &str| {
        parsed_quietly(&[&format!("--sdr-buffer-size={arg}")])
            .device
            .sdr_buf_size
    };
    assert_eq!(defaults().device.sdr_buf_size, 128 * 1024);
    assert_eq!(size("256"), 256 * 1024);
    assert_eq!(size("0"), 0);
    assert_eq!(size("-1"), u32::MAX - 1023);
    assert_eq!(size("4194304"), 0, "2^22 KiB wraps");
    assert_eq!(size("2147483647"), u32::MAX - 1023);
}

#[test]
fn intervals_are_milliseconds_narrowed_the_way_c_stores_them() {
    let heartbeat = |arg: &str| {
        parsed_quietly(&[&format!("--net-heartbeat={arg}")])
            .net
            .net_heartbeat_interval
    };
    assert_eq!(defaults().net.net_heartbeat_interval, 60_000);
    assert_eq!(heartbeat("5"), 5_000);
    assert_eq!(heartbeat("0.0019"), 1);
    assert_eq!(heartbeat("-1.5"), -1_500);
    assert_eq!(heartbeat("abc"), 0);
    // 4294967.296 s is 2^32 ms: the int64 result is cut to its low 32 bits.
    assert_eq!(heartbeat("4294967.296"), 0);
    assert_eq!(heartbeat("4294967.297"), 1);

    let flush = |arg: &str| {
        parsed_quietly(&[&format!("--net-ro-interval={arg}")])
            .net
            .net_output_flush_interval
    };
    assert_eq!(flush("0.25"), 250);
    let reduce = |arg: &str| {
        parsed_quietly(&[&format!("--net-ro-interval-beast-reduce={arg}")])
            .net
            .net_output_flush_interval_beast_reduce
    };
    assert_eq!(defaults().net.net_output_flush_interval_beast_reduce, -1);
    assert_eq!(reduce("0.5"), 500);
    assert_eq!(reduce("30"), 30_000, "no upper clamp at parse time");
}

#[test]
fn connector_delay_is_a_64_bit_millisecond_count() {
    let delay = |arg: &str| {
        parsed_quietly(&[&format!("--net-connector-delay={arg}")])
            .net
            .net_connector_delay
    };
    assert_eq!(defaults().net.net_connector_delay, 15_000);
    assert_eq!(delay("2"), 2_000);
    assert_eq!(delay("0"), 0);
    assert_eq!(delay("-3"), -3_000);
    assert_eq!(delay("4294967.296"), 4_294_967_296, "not narrowed");
}

#[test]
fn json_vrs_and_api_intervals() {
    let json = |arg: &str| {
        parsed_quietly(&[&format!("--net-json-port-interval={arg}")])
            .net
            .net_output_json_interval
    };
    assert_eq!(json("0.5"), 500);
    assert_eq!(json("-2"), -2_000);
    assert_eq!(json("abc"), 0);
    let vrs = |arg: &str| {
        parsed_quietly(&[&format!("--net-vrs-interval={arg}")])
            .net
            .net_output_vrs_interval
    };
    assert_eq!(defaults().net.net_output_vrs_interval, 5_000);
    assert_eq!(vrs("2.5"), 2_500);
    assert_eq!(
        vrs("0"),
        5_000,
        "only a positive value replaces the default"
    );
    assert_eq!(vrs("-1"), 5_000);
    assert_eq!(vrs("nan"), 5_000);
    let config = parsed_quietly(&["--net-vrs-interval=3", "--net-vrs-interval=-1"]);
    assert_eq!(config.net.net_output_vrs_interval, 3_000);
    let delay = |arg: &str| {
        parsed_quietly(&[&format!("--api-shutdown-delay={arg}")])
            .api
            .api_shutdown_delay
    };
    assert_eq!(delay("1.5"), 1_500);
    assert_eq!(delay("-1"), -1_000);
}

#[test]
fn beast_reduce_interval_ignores_negatives_and_is_capped() {
    let interval = |args: &[&str]| parsed_quietly(args).net.net_output_beast_reduce_interval;
    assert_eq!(defaults().net.net_output_beast_reduce_interval, 250);
    assert_eq!(interval(&["--net-beast-reduce-interval=1"]), 1_000);
    assert_eq!(interval(&["--net-beast-reduce-interval=0"]), 0);
    assert_eq!(interval(&["--net-beast-reduce-interval=-1"]), 250);
    assert_eq!(interval(&["--net-beast-reduce-interval=nan"]), 250);
    assert_eq!(interval(&["--net-beast-reduce-interval=14.999"]), 14_999);
    assert_eq!(interval(&["--net-beast-reduce-interval=15"]), 15_000);
    assert_eq!(interval(&["--net-beast-reduce-interval=15.001"]), 15_000);
    assert_eq!(
        interval(&["--net-beast-reduce-interval=1e9"]),
        -727_379_968,
        "the 64-bit millisecond count is cut to 32 bits before the cap is looked at"
    );
    assert_eq!(
        interval(&[
            "--net-beast-reduce-interval=2",
            "--net-beast-reduce-interval=-1"
        ]),
        2_000
    );
}

#[test]
fn beast_reduce_filters_are_single_precision() {
    let config = defaults();
    assert_eq!(
        config.net.beast_reduce_filter_altitude.to_bits(),
        (-1.0_f32).to_bits()
    );
    assert_eq!(
        config.net.beast_reduce_filter_distance.to_bits(),
        0.0_f32.to_bits()
    );

    let altitude = |args: &[&str]| parsed_quietly(args).net.beast_reduce_filter_altitude;
    assert_eq!(altitude(&["--net-beast-reduce-filter-alt=30000"]), 30_000.0);
    assert_eq!(altitude(&["--net-beast-reduce-filter-alt=0"]), -1.0);
    assert_eq!(altitude(&["--net-beast-reduce-filter-alt=-5"]), -1.0);
    assert_eq!(
        altitude(&[
            "--net-beast-reduce-filter-alt=5",
            "--net-beast-reduce-filter-alt=-5"
        ]),
        5.0,
        "a positive value cannot be reset"
    );
    assert_eq!(
        altitude(&["--net-beast-reduce-filter-alt=1e300"]),
        f32::INFINITY
    );

    let distance = |arg: &str| {
        parsed_quietly(&[&format!("--net-beast-reduce-filter-dist={arg}")])
            .net
            .beast_reduce_filter_distance
    };
    assert_eq!(distance("100").to_bits(), 185_200.0_f32.to_bits());
    assert_eq!(distance("-1").to_bits(), (-1852.0_f32).to_bits());
    assert_eq!(distance("0.1").to_bits(), (0.1_f32 * 1852.0_f32).to_bits());
    assert_eq!(distance("1e300"), f32::INFINITY);
    assert!(distance("nan").is_nan());
}

// ---------------------------------------------------------------------------------------------
// --net-connector
// ---------------------------------------------------------------------------------------------

fn connectors(args: &[&str]) -> Vec<NetConnector> {
    parsed_quietly(args).net.net_connectors
}

#[test]
fn connectors_append_in_command_line_order() {
    assert_eq!(defaults().net.net_connectors.len(), 0);
    let all = connectors(&[
        "--net-connector=a,1,beast_in",
        "--net-connector",
        "b,2,raw_out,c,3",
        "--net-connector=d,4,sbs_out,silent_fail,uuid=zz",
    ]);
    let addresses: Vec<_> = all.iter().map(|c| c.address.clone()).collect();
    assert_eq!(
        addresses,
        vec![Some(bytes("a")), Some(bytes("b")), Some(bytes("d"))]
    );
    assert_eq!(
        all.get(1).and_then(|c| c.address1.clone()),
        Some(bytes("c"))
    );
    assert_eq!(all.get(1).and_then(|c| c.port1.clone()), Some(bytes("3")));
    assert!(all.get(2).is_some_and(|c| c.silent_fail));
    assert_eq!(all.get(2).and_then(|c| c.uuid.clone()), Some(bytes("zz")));
}

#[test]
fn a_connector_keeps_only_its_first_token_as_the_connect_string() {
    let all = connectors(&["--net-connector=127.0.0.1,30005,beast_in"]);
    assert_eq!(all.len(), 1);
    assert_eq!(
        all.first().and_then(|c| c.connect_string.clone()),
        Some(bytes("127.0.0.1"))
    );
    assert_eq!(
        all.first().and_then(|c| c.address0.clone()),
        Some(bytes("127.0.0.1"))
    );
    assert_eq!(
        all.first().and_then(|c| c.port0.clone()),
        Some(bytes("30005"))
    );
}

#[test]
fn every_accepted_protocol_is_accepted_and_the_help_only_one_is_not() {
    for protocol in [
        "beast_out",
        "beast_reduce_out",
        "beast_reduce_plus_out",
        "beast_in",
        "raw_out",
        "raw_in",
        "vrs_out",
        "sbs_in",
        "sbs_in_mlat",
        "sbs_in_jaero",
        "sbs_in_prio",
        "sbs_out",
        "sbs_out_replay",
        "sbs_out_mlat",
        "sbs_out_jaero",
        "sbs_out_prio",
        "asterix_out",
        "asterix_in",
        "json_out",
        "feedmap_out",
        "gpsd_in",
        "uat_in",
        "planefinder_in",
    ] {
        assert_eq!(
            connectors(&[&format!("--net-connector=h,1,{protocol}")]).len(),
            1,
            "{protocol}"
        );
    }
    for protocol in ["uat_replay_out", "BEAST_IN", "beast_in ", ""] {
        let run = parse(&[&format!("--net-connector=h,1,{protocol}")]);
        assert_eq!(run.outcome, ArgpOutcome::Failed, "{protocol:?}");
        assert!(
            stderr(&run).starts_with(&format!(
                "--net-connector: Unknown protocol: {protocol}\nSupported protocols: "
            )),
            "{protocol:?}"
        );
    }
}

#[test]
fn connector_errors_print_their_lines_and_fail() {
    let run = parse(&["--net-connector=a,1"]);
    assert_eq!(run.outcome, ArgpOutcome::Failed);
    assert_eq!(
        stderr(&run),
        "--net-connector: Wrong format: a,1\nCorrect syntax: --net-connector=ip,port,protocol\n"
    );
    let run = parse(&["--net-connector=,1,beast_in"]);
    assert_eq!(
        stderr(&run),
        "--net-connector: ip and port can't be empty!\nCorrect syntax: --net-connector=ip,port,protocol\n"
    );
    let run = parse(&["--net-connector=a,,beast_in"]);
    assert_eq!(
        stderr(&run),
        "--net-connector: port must be in range 1 to 65536\n"
    );
    for port in ["0", "65537", "-1", "abc"] {
        let run = parse(&[&format!("--net-connector=a,{port},beast_in")]);
        assert_eq!(run.outcome, ArgpOutcome::Failed, "{port}");
    }
    for port in ["1", "65536", "99abc"] {
        assert_eq!(
            connectors(&[&format!("--net-connector=a,{port},beast_in")]).len(),
            1,
            "{port}"
        );
    }
}

#[test]
fn a_failing_connector_stops_the_walk_at_that_argument() {
    let run = parse(&[
        "--net-connector=a,1",
        "--lat=5",
        "--net-connector=b,2,beast_in",
    ]);
    assert_eq!(run.outcome, ArgpOutcome::Failed);
    assert_eq!(
        run.config.receiver.lat_string,
        defaults().receiver.lat_string
    );
}

#[test]
fn a_connector_does_not_imply_net() {
    assert!(!connectors_config(&["--net-connector=a,1,beast_in"]).net.net);
}

fn connectors_config(args: &[&str]) -> Config {
    parsed_quietly(args)
}

#[test]
fn viewadsb_models_its_default_connector_as_an_empty_list() {
    let none = parse_as("viewadsb", &[]);
    assert_eq!(none.outcome, ArgpOutcome::Parsed);
    assert!(
        none.config.net.net_connectors.is_empty(),
        "after_parse adds the default"
    );
    let one = parse_as("viewadsb", &["--net-connector=h,1,beast_in"]);
    assert_eq!(one.config.net.net_connectors.len(), 1);
    let two = parse_as(
        "viewadsb",
        &["--net-connector=h,1,beast_in", "--net-connector=i,2,raw_in"],
    );
    assert_eq!(two.config.net.net_connectors.len(), 2);
}

// ---------------------------------------------------------------------------------------------
// --uuid and --uuid-file
// ---------------------------------------------------------------------------------------------

/// The text of the `uuid` buffer up to its first NUL.
fn uuid_text(config: &Config) -> String {
    let bytes: Vec<u8> = config
        .net
        .uuid
        .iter()
        .copied()
        .take_while(|b| *b != 0)
        .collect();
    String::from_utf8_lossy(&bytes).into_owned()
}

#[test]
fn uuid_is_copied_up_to_47_bytes() {
    assert_eq!(uuid_text(&parsed_quietly(&["--uuid=abc"])), "abc");
    assert_eq!(uuid_text(&parsed_quietly(&["--uuid="])), "");
    let long = "x".repeat(60);
    let config = parsed_quietly(&[&format!("--uuid={long}")]);
    assert_eq!(uuid_text(&config), "x".repeat(47));
    assert_eq!(config.net.uuid.last(), Some(&0));
}

#[test]
fn a_repeated_uuid_keeps_the_tail_of_the_earlier_one() {
    // snprintf writes "xy" and its NUL, and leaves the rest of the buffer: the
    // earlier value's bytes from index 3 on are still there. (Before readsb
    // `a20dff7` the copy was strncpy, which zeroed the whole tail.)
    let config = parsed_quietly(&["--uuid=abcdefgh", "--uuid=xy"]);
    assert_eq!(uuid_text(&config), "xy");
    assert_eq!(config.net.uuid.get(2), Some(&0));
    assert_eq!(config.net.uuid.get(3..8), Some(b"defgh".as_slice()));
    assert!(config.net.uuid.iter().skip(8).all(|byte| *byte == 0));
}

/// A scratch directory holding the `--uuid-file` inputs.
struct Files {
    dir: PathBuf,
}

impl Files {
    fn new(tag: &str) -> Result<Self, String> {
        let dir =
            std::env::temp_dir().join(format!("oxide1090-cli-net-{tag}-{}", std::process::id()));
        drop(fs::remove_dir_all(&dir));
        fs::create_dir_all(&dir).map_err(|err| format!("creating {}: {err}", dir.display()))?;
        Ok(Self { dir })
    }

    fn write(&self, name: &str, content: &[u8]) -> Result<String, String> {
        let path = self.dir.join(name);
        fs::write(&path, content).map_err(|err| format!("writing {}: {err}", path.display()))?;
        Ok(path.to_string_lossy().into_owned())
    }

    fn path(&self, name: &str) -> String {
        self.dir.join(name).to_string_lossy().into_owned()
    }

    fn dir(&self) -> String {
        self.dir.to_string_lossy().into_owned()
    }
}

impl Drop for Files {
    fn drop(&mut self) {
        drop(fs::remove_dir_all(&self.dir));
    }
}

#[test]
fn uuid_file_reads_once_keeps_newlines_and_the_earlier_tail() {
    let files = Files::new("unit").unwrap();
    let short = files.write("short", b"xyz").unwrap();
    let config = parsed_quietly(&["--uuid=ABCDEF", &format!("--uuid-file={short}")]);
    assert_eq!(uuid_text(&config), "xyzDEF");

    let newline = files.write("newline", b"0123-4567\n").unwrap();
    assert_eq!(
        uuid_text(&parsed_quietly(&[&format!("--uuid-file={newline}")])),
        "0123-4567\n"
    );

    let exact = files.write("exact", &[b'e'; 48]).unwrap();
    let config = parsed_quietly(&[&format!("--uuid-file={exact}")]);
    assert_eq!(uuid_text(&config), "e".repeat(47));

    let long = files.write("long", &[b'l'; 100]).unwrap();
    let config = parsed_quietly(&[&format!("--uuid-file={long}")]);
    assert_eq!(uuid_text(&config), "l".repeat(47));

    let empty = files.write("empty", b"").unwrap();
    let config = parsed_quietly(&["--uuid=keep", &format!("--uuid-file={empty}")]);
    assert_eq!(uuid_text(&config), "keep");
}

#[test]
fn uuid_file_failures_are_reported_without_a_newline_and_never_fatal() {
    let files = Files::new("fail").unwrap();
    let missing = files.path("missing");
    let run = parse(&[&format!("--uuid-file={missing}"), "--lat=5"]);
    assert_eq!(run.outcome, ArgpOutcome::Parsed);
    assert_eq!(
        stderr(&run),
        "ERRROR: --uuid-file could not be opened! (No such file or directory)"
    );
    assert!(run.config.receiver.lat_string.is_some(), "parsing went on");

    let dir = files.dir();
    let run = parse(&[&format!("--uuid-file={dir}")]);
    assert_eq!(run.outcome, ArgpOutcome::Parsed);
    assert_eq!(
        stderr(&run),
        "ERRROR: --uuid-file could not be read! (Is a directory)"
    );
}

// ---------------------------------------------------------------------------------------------
// Device types and device options
// ---------------------------------------------------------------------------------------------

const AFTER_ERROR: &str = "ERROR: SDR / device type specific options must be specified AFTER the --device-type xyz parameter.\n";
const MISMATCH_ERROR: &str =
    "ERROR: Unknown SDR specific option / Mismatch between option and specified device type.\n";

#[test]
fn device_types_are_matched_without_regard_to_case() {
    assert_eq!(defaults().device.sdr_type, SdrType::None);
    for (arg, expected) in [
        ("modesbeast", SdrType::ModesBeast),
        ("MODESBEAST", SdrType::ModesBeast),
        ("gnshulc", SdrType::Gns),
        ("GnsHulc", SdrType::Gns),
        ("ifile", SdrType::Ifile),
        ("IFILE", SdrType::Ifile),
        ("none", SdrType::None),
        ("None", SdrType::None),
    ] {
        let config = parsed_quietly(&[&format!("--device-type={arg}")]);
        assert_eq!(config.device.sdr_type, expected, "{arg}");
    }
    let config = parsed_quietly(&["--device-type", "ifile"]);
    assert_eq!(config.device.sdr_type, SdrType::Ifile);
}

#[test]
fn an_unknown_device_type_lists_the_types_of_the_default_build() {
    for arg in [
        "rtlsdr", "bladerf", "ubladerf", "hackrf", "plutosdr", "soapysdr", "bogus", "", "ifile ",
    ] {
        let run = parse(&[&format!("--device-type={arg}")]);
        assert_eq!(run.outcome, ArgpOutcome::Failed, "{arg:?}");
        assert_eq!(
            stderr(&run),
            format!(
                "SDR type '{arg}' not recognized; supported SDR types are:\n  modesbeast\n  gnshulc\n  ifile\n  none\nERROR: Unknown device type:{arg}\n"
            ),
            "{arg:?}"
        );
    }
}

#[test]
fn a_later_device_type_replaces_the_type_and_keeps_the_handler_state() {
    let config = parsed_quietly(&[
        "--device-type=modesbeast",
        "--beast-serial=/dev/a",
        "--beast-crc-off",
        "--device-type=ifile",
        "--ifile=x.bin",
        "--device-type=gnshulc",
    ]);
    assert_eq!(config.device.sdr_type, SdrType::Gns);
    assert_eq!(config.device.beast_serial, Some(bytes("/dev/a")));
    assert!(!config.device.beast.crc);
    assert_eq!(config.device.ifile.filename, Some(bytes("x.bin")));
}

#[test]
fn a_device_option_needs_a_device_type_before_it() {
    let options = [
        "--beast-serial=/dev/x",
        "--beast-baudrate=9600",
        "--beast-df1117-on",
        "--beast-df045-on",
        "--beast-mlat-off",
        "--beast-crc-off",
        "--beast-fec-off",
        "--beast-modeac",
        "--ifile=x",
        "--iformat=sc16",
        "--throttle",
    ];
    for option in options {
        let run = parse(&[option]);
        assert_eq!(run.outcome, ArgpOutcome::Failed, "{option}");
        assert_eq!(stderr(&run), AFTER_ERROR, "{option}");
        assert_eq!(run.config, defaults(), "{option}");
        let run = parse(&["--device-type=none", option]);
        assert_eq!(stderr(&run), AFTER_ERROR, "{option} after none");
        let run = parse(&[option, "--device-type=ifile"]);
        assert_eq!(stderr(&run), AFTER_ERROR, "{option} before the type");
    }
}

#[test]
fn beast_options_apply_to_both_beast_types_and_to_neither_other() {
    for device in ["modesbeast", "gnshulc"] {
        let type_option = format!("--device-type={device}");
        let config = parsed_quietly(&[
            &type_option,
            "--beast-serial=/dev/ttyS3",
            "--beast-baudrate=115200",
            "--beast-df1117-on",
            "--beast-df045-on",
            "--beast-mlat-off",
            "--beast-crc-off",
            "--beast-fec-off",
            "--beast-modeac",
        ]);
        let device = &config.device;
        assert_eq!(device.beast_serial, Some(bytes("/dev/ttyS3")));
        assert_eq!(device.beast_baudrate, 115_200);
        assert!(device.beast.filter_df1117 && device.beast.filter_df045);
        assert!(!device.beast.mlat_timestamp && !device.beast.crc && !device.beast.fec);
        assert!(device.beast.mode_ac);
        assert!(config.decode.mode_ac);
        assert!(!config.decode.mode_ac_auto);
        let run = parse(&[&type_option, "--ifile=x"]);
        assert_eq!(stderr(&run), MISMATCH_ERROR);
        assert_eq!(run.outcome, ArgpOutcome::Failed);
    }
    for option in [
        "--beast-serial=/dev/x",
        "--beast-df1117-on",
        "--beast-modeac",
    ] {
        let run = parse(&["--device-type=ifile", option]);
        assert_eq!(stderr(&run), MISMATCH_ERROR, "{option}");
    }
}

#[test]
fn beast_modeac_clears_mode_ac_auto_and_a_later_modeac_auto_sets_it_again() {
    let config = parsed_quietly(&[
        "--modeac-auto",
        "--device-type=modesbeast",
        "--beast-modeac",
    ]);
    assert!(config.decode.mode_ac && !config.decode.mode_ac_auto);
    let config = parsed_quietly(&[
        "--device-type=modesbeast",
        "--beast-modeac",
        "--modeac-auto",
    ]);
    assert!(config.decode.mode_ac && config.decode.mode_ac_auto);
}

#[test]
fn beast_baudrate_is_not_validated_and_narrows_to_int() {
    let baud = |arg: &str| {
        parsed_quietly(&[
            "--device-type=modesbeast",
            &format!("--beast-baudrate={arg}"),
        ])
        .device
        .beast_baudrate
    };
    assert_eq!(baud("9600"), 9_600);
    assert_eq!(baud("abc"), 0);
    assert_eq!(baud("-1"), -1);
    assert_eq!(baud("4294967297"), 1);
    assert_eq!(baud("2147483648"), i32::MIN);
}

#[test]
fn ifile_options_and_format_names() {
    let config = parsed_quietly(&[
        "--device-type=ifile",
        "--ifile=-",
        "--iformat=Sc16Q11",
        "--throttle",
    ]);
    assert_eq!(config.device.ifile.filename, Some(bytes("-")));
    assert_eq!(config.device.ifile.input_format, IfileFormat::Sc16Q11);
    assert!(config.device.ifile.throttle);
    for (arg, expected) in [
        ("uc8", IfileFormat::Uc8),
        ("UC8", IfileFormat::Uc8),
        ("sc16", IfileFormat::Sc16),
    ] {
        let config = parsed_quietly(&["--device-type=ifile", &format!("--iformat={arg}")]);
        assert_eq!(config.device.ifile.input_format, expected, "{arg}");
    }
    let config = parsed_quietly(&["--device-type=ifile", "--ifile=a", "--ifile=b"]);
    assert_eq!(config.device.ifile.filename, Some(bytes("b")));
}

#[test]
fn a_bad_iformat_prints_its_message_and_then_the_mismatch_error() {
    for arg in ["bad", "", "sc16q1", "uc8 "] {
        let run = parse(&["--device-type=ifile", &format!("--iformat={arg}")]);
        assert_eq!(run.outcome, ArgpOutcome::Failed, "{arg:?}");
        assert_eq!(
            stderr(&run),
            format!(
                "Input format '{arg}' not understood (supported values: UC8, SC16, SC16Q11)\n{MISMATCH_ERROR}"
            ),
            "{arg:?}"
        );
    }
}

// ---------------------------------------------------------------------------------------------
// Differential tests against the C reference
// ---------------------------------------------------------------------------------------------

/// The harness, or an early `return Ok(())` from the calling test after reporting the skip. A
/// macro, not a function, so the `eprintln!` sits in the test function itself, where
/// `clippy.toml`'s `allow-print-in-tests` applies.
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

/// Runs every vector (each a full `argv`, `argv[0]` first) and returns the mismatches.
fn collect_mismatches(harness: &Harness, vectors: &[Vec<String>]) -> Result<Vec<String>, String> {
    let mut mismatches = Vec::new();
    for vector in vectors {
        let argv: Vec<&str> = vector.iter().map(String::as_str).collect();
        if let Some(mismatch) = compare(harness, &argv)? {
            mismatches.push(mismatch);
        }
    }
    Ok(mismatches)
}

/// Turns a mismatch list into the test result.
fn verdict(vector_count: usize, mismatches: &[String]) -> Result<(), String> {
    if mismatches.is_empty() {
        return Ok(());
    }
    let shown: Vec<&str> = mismatches.iter().take(8).map(String::as_str).collect();
    Err(format!(
        "{} of {vector_count} vectors differ:\n{}",
        mismatches.len(),
        shown.join("\n")
    ))
}

/// Runs the vectors, reports the counts, and returns the verdict from the calling test.
macro_rules! run_vectors {
    ($name:expr, $harness:expr, $vectors:expr) => {{
        let mismatches = collect_mismatches(&$harness, &$vectors)?;
        eprintln!(
            "differential {}: {} vectors, {} mismatches",
            $name,
            $vectors.len(),
            mismatches.len()
        );
        verdict($vectors.len(), &mismatches)
    }};
}

/// A vector for `argv[0]` `readsb`.
fn readsb(args: &[&str]) -> Vec<String> {
    let mut vector = vec!["readsb".to_owned()];
    vector.extend(args.iter().map(|arg| (*arg).to_owned()));
    vector
}

/// A vector for the given `argv[0]`.
fn with_argv0(argv0: &str, args: &[&str]) -> Vec<String> {
    let mut vector = vec![argv0.to_owned()];
    vector.extend(args.iter().map(|arg| (*arg).to_owned()));
    vector
}

/// Every option in `options` with every value in `values`, as `--opt=value`; the first
/// `separate` values also as `--opt value`.
fn option_values(options: &[&str], values: &[&str], separate: usize) -> Vec<Vec<String>> {
    let mut vectors = Vec::new();
    for option in options {
        for (index, value) in values.iter().enumerate() {
            vectors.push(readsb(&[&format!("{option}={value}")]));
            if index < separate {
                vectors.push(readsb(&[option, value]));
            }
        }
        vectors.push(readsb(&[option]));
        vectors.push(readsb(&[&format!("{option}=1"), &format!("{option}=2")]));
        vectors.push(readsb(&[&format!("{option}=1"), "--bogus"]));
        vectors.push(readsb(&[&format!("{option}=1"), "stray"]));
    }
    vectors
}

const PORT_VALUES: &[&str] = &[
    "0",
    "30005",
    "",
    "1,2,3",
    "a b",
    "-1",
    "99999",
    "x,y",
    "0.0.0.0",
    "127.0.0.1",
    "::1",
    " 5",
    "30005,",
    ",,",
];

#[test]
fn differential_network_strings() -> Result<(), String> {
    let harness = harness_or_skip!();
    let options: Vec<&str> = string_cases().iter().map(|(option, _)| *option).collect();
    let mut vectors = option_values(&options, PORT_VALUES, 3);
    vectors.push(readsb(&["--net-api-port=0", "--net-api-port=8080"]));
    vectors.push(readsb(&["--net-api-port", "", "--lat=1"]));
    vectors.push(readsb(&["--net-garbage=0", "--net-garbage=30010"]));
    vectors.push(readsb(&[
        "--net-bo-port=1",
        "--net-bi-port=2",
        "--net-bo-port=3",
    ]));
    vectors.push(readsb(&[
        "--net-ro-port=1",
        "--net-ri-port=2",
        "--net-sbs-port=3",
        "--net",
    ]));
    run_vectors!("network strings", harness, vectors)
}

#[test]
fn differential_network_flags() -> Result<(), String> {
    let harness = harness_or_skip!();
    let mut vectors = Vec::new();
    for switch in [
        "--net",
        "--net-only",
        "--net-kinetic-forward-mlat",
        "--net-asterix-reduce",
        "--net-beast-reduce-optimize-for-mlat",
        "--net-sbs-reduce",
        "--net-json-port-include-noposition",
        "--net-json-port-wind-triggered",
        "--tar1090-use-api",
        "--net-verbatim",
        "--net-receiver-id",
        "--net-ingest",
    ] {
        vectors.push(readsb(&[switch]));
        vectors.push(readsb(&[switch, switch]));
        vectors.push(readsb(&[&format!("{switch}=1")]));
        vectors.push(readsb(&[switch, "stray"]));
        vectors.push(readsb(&[switch, "--net-bo-port=5"]));
        vectors.push(with_argv0("viewadsb", &[switch]));
    }
    vectors.push(readsb(&[
        "--net",
        "--net-only",
        "--net-receiver-id",
        "--net-ingest",
    ]));
    run_vectors!("network flags", harness, vectors)
}

const NUMBERS: &[&str] = &[
    "0",
    "1",
    "2",
    "5",
    "-1",
    "-5",
    "10",
    "0.5",
    "-0.5",
    "0.001",
    "0.0019",
    "0.25",
    "14.999",
    "15",
    "15.001",
    "1e1",
    "1e3",
    "1e-3",
    "0x10",
    "0x1p4",
    "abc",
    "",
    "nan",
    "-nan",
    "inf",
    "-inf",
    "1e30",
    "-1e30",
    "1e300",
    "-1e300",
    "1e19",
    "9223372036854775807",
    "9223372036854775808",
    "-9223372036854775809",
    "9999999999999",
    "  7",
    "7  ",
    "5,5",
    "3.999",
    "2147483647",
    "2147483648",
    "2147483649",
    "-2147483648",
    "-2147483649",
    "4294967295",
    "4294967296",
    "4294967297",
    "4294967.296",
    "4294967.297",
    "2147483.647",
    "2147483.648",
    "4194303",
    "4194304",
    "8388608",
    "1048576",
    "30000",
    "100",
    "128",
    "256",
    "1.5",
    "3e38",
    "3.5e38",
    "1e-300",
    "0.1",
];

#[test]
fn differential_network_numbers() -> Result<(), String> {
    let harness = harness_or_skip!();
    let mut vectors = option_values(
        &[
            "--net-heartbeat",
            "--net-ro-size",
            "--net-ro-interval",
            "--net-ro-interval-beast-reduce",
            "--net-beast-reduce-interval",
            "--net-beast-reduce-filter-alt",
            "--net-beast-reduce-filter-dist",
            "--net-vrs-interval",
            "--net-json-port-interval",
            "--api-shutdown-delay",
            "--net-buffer",
            "--net-connector-delay",
            "--sdr-buffer-size",
            "--decode-threads",
        ],
        NUMBERS,
        3,
    );
    for combination in [
        &[
            "--net-beast-reduce-interval=2",
            "--net-beast-reduce-interval=-1",
        ][..],
        &[
            "--net-beast-reduce-interval=20",
            "--net-beast-reduce-interval=1",
        ],
        &[
            "--net-beast-reduce-interval=1",
            "--net-beast-reduce-interval=nan",
        ],
        &[
            "--net-beast-reduce-filter-alt=5",
            "--net-beast-reduce-filter-alt=-5",
        ],
        &[
            "--net-beast-reduce-filter-dist=5",
            "--net-beast-reduce-filter-dist=-5",
        ],
        &["--net-vrs-interval=3", "--net-vrs-interval=0"],
        &["--net-vrs-interval=0", "--net-vrs-interval=3"],
        &["--net-connector-delay=1", "--net-connector-delay=abc"],
        &["--decode-threads=3", "--decode-threads=0"],
        &["--sdr-buffer-size=64", "--sdr-buffer-size=abc"],
        &["--net-heartbeat=1", "--net-ro-interval=2", "--net-buffer=4"],
    ] {
        vectors.push(readsb(combination));
    }
    for argv0 in ["viewadsb", "oxide1090-viewadsb"] {
        vectors.push(with_argv0(argv0, &["--net-connector-delay=3"]));
    }
    run_vectors!("network numbers", harness, vectors)
}

const CONNECTOR_PROTOCOLS: &[&str] = &[
    "beast_out",
    "beast_reduce_out",
    "beast_reduce_plus_out",
    "beast_in",
    "raw_out",
    "raw_in",
    "vrs_out",
    "sbs_in",
    "sbs_in_mlat",
    "sbs_in_jaero",
    "sbs_in_prio",
    "sbs_out",
    "sbs_out_replay",
    "sbs_out_mlat",
    "sbs_out_jaero",
    "sbs_out_prio",
    "asterix_out",
    "asterix_in",
    "json_out",
    "feedmap_out",
    "gpsd_in",
    "uat_in",
    "planefinder_in",
    "uat_replay_out",
    "sbs_in_replay",
    "BEAST_IN",
    "Beast_In",
    "beast_in ",
    " beast_in",
    "beast_inx",
    "beast",
    "",
    "silent",
    "uuid",
    "beast_out_x",
];

const CONNECTOR_SPECS: &[&str] = &[
    "",
    ",",
    ",,",
    ",,,",
    "a",
    "a,1",
    "a,1,",
    "a,,beast_in",
    ",1,beast_in",
    ",,beast_in",
    ",1",
    "silent_fail",
    "silent_fail,silent_fail",
    "uuid=",
    "uuid=abc",
    "uuid=a,uuid=b",
    "uuid=abc,silent_fail",
    "silent_fail,uuid=abc",
    "silent_fail,a,1,beast_in",
    "a,silent_fail,1,beast_in",
    "a,1,silent_fail,beast_in",
    "a,1,beast_in,silent_fail",
    "uuid=u,a,1,beast_in",
    "a,uuid=u,1,beast_in",
    "a,1,uuid=u,beast_in",
    "a,1,beast_in,uuid=u",
    "a,1,beast_in,uuid=",
    "uuid=u,silent_fail,a,1,beast_in,b,2",
    "silent_fail,silent_fail,a,1,beast_in",
    "silent_failx,1,beast_in",
    "Silent_Fail,a,1,beast_in",
    "uuidx=3,a,1,beast_in",
    "UUID=3,a,1,beast_in",
    "a,1,beast_in,b",
    "a,1,beast_in,b,2",
    "a,1,beast_in,,",
    "a,1,beast_in,b,",
    "a,1,beast_in,,2",
    "a,1,beast_in,b,2,c",
    "a,1,beast_in,b,2,c,d,e,f",
    "a,1,beast_in,b,2,silent_fail,uuid=x",
    "127.0.0.1,30005,beast_in",
    "localhost,30005,raw_out",
    "::1,30005,sbs_out",
    "[::1],30005,sbs_out",
    "a,0,beast_in",
    "a,1,beast_in",
    "a,2,beast_in",
    "a,65535,beast_in",
    "a,65536,beast_in",
    "a,65537,beast_in",
    "a,99999999999,beast_in",
    "a,-1,beast_in",
    "a,abc,beast_in",
    "a,80abc,beast_in",
    "a, 80,beast_in",
    "a,+80,beast_in",
    "a,0x50,beast_in",
    "a,1e3,beast_in",
    "a,1.5,beast_in",
    "a,65536abc,beast_in",
    "a,9223372036854775808,beast_in",
    "a,-9223372036854775809,beast_in",
    "a,1,beast_in,b,0",
    "a,1,bogus,b,2",
    " a,1,beast_in",
    "a ,1,beast_in",
];

#[test]
fn differential_connectors() -> Result<(), String> {
    let harness = harness_or_skip!();
    let mut vectors = Vec::new();
    for spec in CONNECTOR_SPECS {
        vectors.push(readsb(&[&format!("--net-connector={spec}")]));
        vectors.push(readsb(&["--net-connector", spec]));
        vectors.push(with_argv0(
            "viewadsb",
            &[&format!("--net-connector={spec}")],
        ));
    }
    for protocol in CONNECTOR_PROTOCOLS {
        vectors.push(readsb(&[&format!("--net-connector=h,30005,{protocol}")]));
        vectors.push(readsb(&[&format!(
            "--net-connector=h,30005,{protocol},h2,30006"
        )]));
    }
    let many_tokens = format!("a,1,beast_in{}", ",x".repeat(200));
    vectors.push(readsb(&[&format!("--net-connector={many_tokens}")]));
    let silent_after_many = format!("a,1,beast_in{},silent_fail", ",x".repeat(130));
    vectors.push(readsb(&[&format!("--net-connector={silent_after_many}")]));
    let uuid_first = format!("uuid=q,{}", ",".repeat(126));
    vectors.push(readsb(&[&format!(
        "--net-connector={uuid_first}a,1,beast_in"
    )]));
    for combination in [
        &[
            "--net-connector=a,1,beast_in",
            "--net-connector=b,2,raw_out",
        ][..],
        &[
            "--net-connector=a,1,beast_in",
            "--net-connector=b,2,raw_out",
            "--net-connector=c,3,sbs_out",
        ],
        &[
            "--net-connector=a,1,beast_in",
            "--net-connector=a,1,beast_in",
        ],
        &["--net-connector=a,1,beast_in", "--net-connector=bad"],
        &["--net-connector=bad", "--net-connector=a,1,beast_in"],
        &[
            "--net-connector=a,1,beast_in",
            "--lat=1",
            "--net-connector=b,2,raw_in",
            "--net",
        ],
        &["--net-connector=a,1,beast_in", "--net-connector-delay=3"],
        &["--net-connector=a,1,beast_in", "stray"],
        &["--net-connector"],
        &["--net-connector=a,1,beast_in", "--net-connector"],
        &["--net-conn=a,1,beast_in"],
        &["--net-c=a,1,beast_in"],
        &[
            "--net-connector=a,1,beast_in",
            "--net-connector=b,70000,raw_in",
            "--lat=1",
        ],
    ] {
        vectors.push(readsb(combination));
        let mut viewer = vec!["viewadsb".to_owned()];
        viewer.extend(combination.iter().map(|arg| (*arg).to_owned()));
        vectors.push(viewer);
    }
    for argv0 in ["viewadsb", "/usr/bin/oxide1090-viewadsb"] {
        vectors.push(with_argv0(argv0, &[]));
        vectors.push(with_argv0(
            argv0,
            &["--net-connector=h,1,beast_in", "--net-connector=i,2,raw_in"],
        ));
        vectors.push(with_argv0(
            argv0,
            &[
                "--net-connector=h,1,beast_in",
                "--net-connector=i,2,raw_in",
                "--net-connector=j,3,sbs_in",
            ],
        ));
        vectors.push(with_argv0(
            argv0,
            &["--net-connector=127.0.0.1,30005,beast_in"],
        ));
        vectors.push(with_argv0(
            argv0,
            &["--net-connector=h,1,beast_in", "--no-interactive"],
        ));
        vectors.push(with_argv0(argv0, &["--net-connector=h,1,uat_replay_out"]));
        vectors.push(with_argv0(
            argv0,
            &["--net-connector-delay=2", "--net-connector=h,1,beast_in"],
        ));
        vectors.push(with_argv0(argv0, &["--lat=1"]));
        vectors.push(with_argv0(argv0, &["--net-ro-port=1"]));
        vectors.push(with_argv0(
            argv0,
            &["--uuid=x", "--net-connector=h,1,beast_in"],
        ));
    }
    run_vectors!("connectors", harness, vectors)
}

#[test]
fn differential_uuid() -> Result<(), String> {
    let harness = harness_or_skip!();
    let files = Files::new("diff")?;
    let empty = files.write("empty", b"")?;
    let short = files.write("short", b"xyz")?;
    let one = files.write("one", b"q")?;
    let newline = files.write("newline", b"0123-4567-89ab\n")?;
    let only_newline = files.write("only-newline", b"\n")?;
    let exact47 = files.write("exact47", &[b'f'; 47])?;
    let exact48 = files.write("exact48", &[b'g'; 48])?;
    let long = files.write("long", &[b'h'; 100])?;
    let uuid36 = files.write("uuid36", b"01234567-89ab-cdef-0123-456789abcdef")?;
    let uuid36_nl = files.write("uuid36nl", b"01234567-89ab-cdef-0123-456789abcdef\n")?;
    let with_nul = files.write("with-nul", b"ab\0cd\0\0ef")?;
    let binary = files.write("binary", &[0xff, 0xfe, 0x00, 0x80, 0x41])?;
    let missing = files.path("missing");
    let dir = files.dir();
    let unreadable_name = files.path("no/such/dir/file");

    let mut vectors = Vec::new();
    for value in [
        "",
        "a",
        "abc",
        "01234567-89ab-cdef-0123-456789abcdef",
        &"x".repeat(46),
        &"x".repeat(47),
        &"x".repeat(48),
        &"x".repeat(49),
        &"x".repeat(200),
        "a b",
        "\u{e9}\u{e9}",
        "-",
        "--lat",
    ] {
        vectors.push(readsb(&[&format!("--uuid={value}")]));
        vectors.push(readsb(&["--uuid", value]));
        vectors.push(readsb(&[&format!("--uuid={value}"), "--uuid=zz"]));
        vectors.push(readsb(&[&format!("--uuid={value}"), "stray"]));
    }
    let paths = [
        &empty,
        &short,
        &one,
        &newline,
        &only_newline,
        &exact47,
        &exact48,
        &long,
        &uuid36,
        &uuid36_nl,
        &with_nul,
        &binary,
        &missing,
        &dir,
        &unreadable_name,
    ];
    for path in paths {
        vectors.push(readsb(&[&format!("--uuid-file={path}")]));
        vectors.push(readsb(&["--uuid-file", path]));
        vectors.push(readsb(&[
            "--uuid=ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789abcdefghijkl",
            &format!("--uuid-file={path}"),
        ]));
        vectors.push(readsb(&[
            "--uuid=ABC",
            &format!("--uuid-file={path}"),
            "--uuid=Q",
        ]));
        vectors.push(readsb(&[
            &format!("--uuid-file={path}"),
            "--lat=1",
            "--bogus",
        ]));
        vectors.push(readsb(&[
            &format!("--uuid-file={path}"),
            &format!("--uuid-file={short}"),
        ]));
        vectors.push(readsb(&[
            &format!("--uuid-file={short}"),
            &format!("--uuid-file={path}"),
        ]));
        vectors.push(with_argv0("viewadsb", &[&format!("--uuid-file={path}")]));
    }
    vectors.push(readsb(&["--uuid-file="]));
    vectors.push(readsb(&["--uuid-file=", "--lat=1"]));
    vectors.push(readsb(&["--uuid-file=/dev/null"]));
    vectors.push(readsb(&["--uuid=abc", "--uuid-file=/dev/null"]));
    vectors.push(readsb(&["--uuid-file"]));
    vectors.push(readsb(&["--uuid"]));
    vectors.push(readsb(&["--uui=abc"]));
    vectors.push(readsb(&["--uuid-f=/dev/null"]));
    run_vectors!("uuid and uuid-file", harness, vectors)
}

const DEVICE_TYPES: &[&str] = &[
    "modesbeast",
    "gnshulc",
    "ifile",
    "none",
    "MODESBEAST",
    "ModesBeast",
    "GNSHULC",
    "GnsHulc",
    "IFILE",
    "iFile",
    "NONE",
    "None",
    "rtlsdr",
    "RTLSDR",
    "bladerf",
    "ubladerf",
    "hackrf",
    "plutosdr",
    "soapysdr",
    "bogus",
    "",
    " ifile",
    "ifile ",
    "ifil",
    "modesbeastx",
    "gns",
    "beast",
    "0",
    "\u{e9}",
    "-",
];

const DEVICE_OPTIONS: &[&str] = &[
    "--beast-serial=/dev/ttyS1",
    "--beast-serial=",
    "--beast-baudrate=9600",
    "--beast-baudrate=921800",
    "--beast-baudrate=abc",
    "--beast-baudrate=",
    "--beast-baudrate=-1",
    "--beast-baudrate=2147483648",
    "--beast-baudrate=4294967297",
    "--beast-baudrate=0x10",
    "--beast-baudrate=99999999999999999999",
    "--beast-df1117-on",
    "--beast-df045-on",
    "--beast-mlat-off",
    "--beast-crc-off",
    "--beast-fec-off",
    "--beast-modeac",
    "--beast-modeac=1",
    "--ifile=/tmp/x.bin",
    "--ifile=-",
    "--ifile=",
    "--iformat=uc8",
    "--iformat=UC8",
    "--iformat=sc16",
    "--iformat=SC16",
    "--iformat=sc16q11",
    "--iformat=Sc16Q11",
    "--iformat=bad",
    "--iformat=",
    "--iformat=uc8 ",
    "--iformat=sc16q1",
    "--iformat=sc16q111",
    "--throttle",
    "--throttle=1",
];

#[test]
fn differential_device_types() -> Result<(), String> {
    let harness = harness_or_skip!();
    let mut vectors = Vec::new();
    for device in DEVICE_TYPES {
        vectors.push(readsb(&[&format!("--device-type={device}")]));
        vectors.push(readsb(&["--device-type", device]));
        vectors.push(readsb(&[&format!("--device-type={device}"), "--bogus"]));
        vectors.push(readsb(&[&format!("--device-type={device}"), "stray"]));
        vectors.push(readsb(&[
            &format!("--device-type={device}"),
            "--lat=1",
            "--net",
        ]));
        vectors.push(readsb(&[
            "--device-type=ifile",
            &format!("--device-type={device}"),
        ]));
        vectors.push(readsb(&[
            "--device-type=modesbeast",
            &format!("--device-type={device}"),
            "--beast-crc-off",
        ]));
        vectors.push(readsb(&[
            &format!("--device-type={device}"),
            "--device-type=ifile",
            "--ifile=x",
        ]));
        vectors.push(with_argv0(
            "viewadsb",
            &[&format!("--device-type={device}")],
        ));
    }
    vectors.push(readsb(&["--device-type"]));
    vectors.push(readsb(&["--device=0"]));
    vectors.push(readsb(&["--device", "rtlsdr"]));
    vectors.push(readsb(&["--device-t=ifile"]));
    vectors.push(readsb(&["--dev=ifile"]));
    vectors.push(readsb(&["--device-type=ifile", "--device-type=ifile"]));
    vectors.push(readsb(&["--device-type=rtlsdr", "--device-type=ifile"]));
    vectors.push(readsb(&[
        "--device-type=ifile",
        "--device-type=rtlsdr",
        "--device-type=none",
    ]));
    run_vectors!("device types", harness, vectors)
}

/// Whole command lines mixing device types and options, including the ones that fail part-way.
fn device_combination_vectors() -> Vec<Vec<String>> {
    let mut vectors = Vec::new();
    for combination in [
        &[
            "--device-type=modesbeast",
            "--beast-df1117-on",
            "--beast-df045-on",
            "--beast-mlat-off",
            "--beast-crc-off",
            "--beast-fec-off",
            "--beast-modeac",
            "--beast-baudrate=115200",
            "--beast-serial=/dev/x",
        ][..],
        &[
            "--device-type=gnshulc",
            "--beast-df1117-on",
            "--beast-df045-on",
            "--beast-mlat-off",
            "--beast-crc-off",
            "--beast-fec-off",
            "--beast-modeac",
            "--beast-baudrate=115200",
            "--beast-serial=/dev/x",
        ],
        &[
            "--device-type=ifile",
            "--ifile=a",
            "--iformat=sc16",
            "--throttle",
        ],
        &[
            "--device-type=ifile",
            "--ifile=a",
            "--iformat=bad",
            "--throttle",
        ],
        &[
            "--modeac-auto",
            "--device-type=modesbeast",
            "--beast-modeac",
        ],
        &[
            "--device-type=modesbeast",
            "--beast-modeac",
            "--modeac-auto",
        ],
        &["--device-type=modesbeast", "--modeac", "--beast-modeac"],
        &[
            "--device-type=modesbeast",
            "--beast-crc-off",
            "--device-type=ifile",
            "--ifile=x",
            "--device-type=gnshulc",
            "--beast-fec-off",
        ],
    ] {
        vectors.push(readsb(combination));
    }
    vectors.extend(device_ordering_vectors());
    vectors
}

/// Whole command lines that change the device type part-way, put an option on the wrong side of
/// its type, or fail inside the device handler.
fn device_ordering_vectors() -> Vec<Vec<String>> {
    let mut vectors = Vec::new();
    for combination in [
        &[
            "--device-type=ifile",
            "--ifile=x",
            "--device-type=none",
            "--throttle",
        ][..],
        &[
            "--device-type=ifile",
            "--ifile=x",
            "--device-type=none",
            "--device-type=ifile",
            "--throttle",
        ],
        &["--device-type=ifile", "--beast-serial=/dev/x", "--lat=1"],
        &["--device-type=modesbeast", "--ifile=x", "--lat=1"],
        &["--device-type=ifile", "--iformat=bad", "--lat=1"],
        &["--device-type=ifile", "--iformat=sc16", "--iformat=bad"],
        &["--device-type=ifile", "--iformat=bad", "--iformat=sc16"],
        &["--device-type=ifile", "--ifile"],
        &["--device-type=modesbeast", "--beast-serial"],
        &[
            "--device-type=ifile",
            "--throttle",
            "--net",
            "--net-bo-port=1",
        ],
        &[
            "--device-type=ifile",
            "--freq=1",
            "--gain=3",
            "--ifile=x",
            "--sdr-buffer-size=64",
        ],
        &["--ifile=x", "--device-type=ifile"],
        &["--throttle", "--throttle"],
        &["--device-type=ifile", "--ifile=x", "--device-type=rtlsdr"],
        &[
            "--device-type=ifile",
            "--iformat=sc16",
            "--iformat=UC8",
            "--ifile=a",
            "--ifile=b",
            "--throttle",
            "--throttle",
        ],
        &["--beast-ser=/dev/x"],
        &["--device-type=modesbeast", "--beast-ser=/dev/x"],
        &["--device-type=modesbeast", "--beast-m"],
        &["--device-type=modesbeast", "--beast-d"],
        &["--device-type=modesbeast", "--beast-c"],
        &["--device-type=ifile", "--if=x"],
        &["--device-type=ifile", "--ifor=sc16"],
        &["--device-type=ifile", "--throt"],
    ] {
        vectors.push(readsb(combination));
    }
    vectors
}

#[test]
fn differential_device_options() -> Result<(), String> {
    let harness = harness_or_skip!();
    let mut vectors = Vec::new();
    for option in DEVICE_OPTIONS {
        vectors.push(readsb(&[option]));
        vectors.push(readsb(&[option, "--lat=1"]));
        vectors.push(readsb(&["--device-type=none", option]));
        vectors.push(readsb(&[option, "--device-type=ifile"]));
        vectors.push(readsb(&[option, "--device-type=modesbeast"]));
        vectors.push(with_argv0("viewadsb", &[option]));
        for device in DEVICE_TYPES.iter().take(12) {
            vectors.push(readsb(&[&format!("--device-type={device}"), option]));
            vectors.push(readsb(&[
                &format!("--device-type={device}"),
                option,
                option,
            ]));
            vectors.push(readsb(&[
                &format!("--device-type={device}"),
                option,
                "--lat=1",
            ]));
            vectors.push(readsb(&[
                &format!("--device-type={device}"),
                option,
                "stray",
            ]));
            vectors.push(readsb(&[option, &format!("--device-type={device}")]));
        }
    }
    for value in ["/dev/a", "", "a b", "-", "a,b", "\u{e9}"] {
        for device in ["modesbeast", "gnshulc"] {
            vectors.push(readsb(&[
                &format!("--device-type={device}"),
                "--beast-serial",
                value,
            ]));
            vectors.push(readsb(&[
                &format!("--device-type={device}"),
                &format!("--beast-serial={value}"),
                "--beast-serial=/dev/b",
            ]));
        }
        vectors.push(readsb(&["--device-type=ifile", "--ifile", value]));
        vectors.push(readsb(&[
            "--device-type=ifile",
            &format!("--ifile={value}"),
            "--ifile=/b",
        ]));
    }
    vectors.extend(device_combination_vectors());
    run_vectors!("device options", harness, vectors)
}

#[test]
fn differential_network_combinations() -> Result<(), String> {
    let harness = harness_or_skip!();
    let combinations: &[&[&str]] = &[
        &[
            "--net",
            "--net-connector=a,1,beast_in",
            "--net-bo-port=30005",
            "--net-api-port=8080",
            "--net-garbage=30010",
        ],
        &[
            "--net-receiver-id",
            "--net-ingest",
            "--net-verbatim",
            "--uuid=u",
            "--net-heartbeat=5",
        ],
        &[
            "--net-ro-size=8192",
            "--net-ro-interval=0.1",
            "--net-ro-interval-beast-reduce=0.2",
            "--net-buffer=3",
        ],
        &[
            "--net-beast-reduce-out-port=1",
            "--net-beast-reduce-interval=1",
            "--net-beast-reduce-filter-dist=100",
            "--net-beast-reduce-filter-alt=30000",
            "--net-beast-reduce-optimize-for-mlat",
        ],
        &[
            "--net-sbs-reduce",
            "--net-asterix-reduce",
            "--net-asterix-in-port=1",
            "--net-asterix-out-port=2",
        ],
        &[
            "--net-json-port=1",
            "--net-json-port-interval=0.5",
            "--net-json-port-include-noposition",
            "--net-json-port-wind-triggered",
        ],
        &["--net-vrs-port=1", "--net-vrs-interval=2"],
        &[
            "--net-kinetic-port=1",
            "--net-kinetic-forward-mlat",
            "--net-kinetic-filter-category=C0-C7,A1",
            "--net-kinetic-filter-hexcode=3C8E01-3C8E05",
        ],
        &[
            "--net-uat-in-port=1",
            "--net-uat-replay-port=2",
            "--net-sbs-jaero-port=3",
            "--net-sbs-jaero-in-port=4",
            "--net-sbs-in-port=5",
        ],
        &["--net-bind-address=127.0.0.1", "--net-bind-address=0.0.0.0"],
        &[
            "--api-shutdown-delay=3",
            "--tar1090-use-api",
            "--net-api-port=1",
        ],
        &["--decode-threads=2", "--sdr-buffer-size=256", "--net"],
        &[
            "--net-connector=a,1,beast_in",
            "--net-bo-port=1",
            "--lat=1",
            "--bogus",
        ],
        &["--net-bo-port=1", "--net-connector=bad", "--net-bi-port=2"],
        &["--net-bo-port", "--net-bi-port=2"],
        &["--net-bo-por=1"],
        &["--net-r=1"],
        &["--net-ro=1"],
        &["--net-ro-i=1"],
        &["--net-json-port=1", "--net-json-port"],
        &["--net-beast-reduce-filter-dist"],
        &["--decode-threads"],
        &["--decode"],
        &["--sdr=1"],
        &["--sdr-buffer-size"],
        &["--api-shutdown-delay"],
        &["--net=1", "--net-only=1"],
    ];
    let mut vectors: Vec<Vec<String>> = combinations.iter().map(|c| readsb(c)).collect();
    vectors.push(with_argv0("viewadsb", &["--net-api-port=1"]));
    vectors.push(with_argv0("viewadsb", &["--device-type=ifile"]));
    vectors.push(with_argv0(
        "viewadsb",
        &["--net-bo-port=1", "--net-connector=h,1,beast_in"],
    ));
    run_vectors!("network combinations", harness, vectors)
}
