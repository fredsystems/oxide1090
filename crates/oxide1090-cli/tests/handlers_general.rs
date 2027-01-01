// Copyright (C) 2026 Fred Clausen
// SPDX-License-Identifier: GPL-3.0-or-later

//! The General-group option handlers (`parse_opt`), two ways.
//!
//! - Unit tests: what each option stores, how it repeats, and what it prints, checked against
//!   the C source.
//! - Differential tests: fixed lists of argument vectors run through the C reference's real
//!   option parsing (`config_dump` with `HARNESS_STAGE=parse`) and through `argp_parse` driving
//!   `parse_opt`; exit status, the dump, the parse-time messages, and the permuted `argv` must all
//!   agree (see `support/parse_diff.rs`). Skipped, not failed, when `OXIDE1090_READSB_HARNESS` is
//!   unset; the skip is reported with `eprintln!`, which test code may do.

mod support;

#[path = "support/parse_diff.rs"]
mod parse_diff;

use oxide1090_cli::{
    ArgpOutcome, BufferConsole, Config, CrcFixMode, Getopt, HandlerResult, HostLimits, OptionKey,
    Ordering as ScanOrdering, Personality, READSB_OPTIONS, parse_opt,
};
use oxide1090_difftest::Harness;

use parse_diff::{RustRun, compare, run_rust};

/// Parses `args` as `readsb` would, with `argv[0]` set to `program`.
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

/// The text of an argv element, for assertions.
fn element(run: &RustRun, index: usize) -> String {
    run.argv
        .get(index)
        .map(|bytes| String::from_utf8_lossy(bytes).into_owned())
        .unwrap_or_default()
}

// ---------------------------------------------------------------------------------------------
// Dispatch
// ---------------------------------------------------------------------------------------------

/// The keys of the rows under the `General options:` header of the readsb table, hidden rows
/// included.
fn general_group_keys() -> Vec<OptionKey> {
    let mut keys = Vec::new();
    let mut inside = false;
    for row in READSB_OPTIONS {
        match (row.name, row.doc) {
            (None, Some("General options:")) => inside = true,
            (None, Some(doc)) if doc.ends_with("options:") => inside = false,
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
fn every_general_group_key_is_handled_except_device_type() {
    let keys = general_group_keys();
    assert_eq!(keys.len(), 68, "the General group has 68 rows");
    for key in keys {
        let result = handle(key, "100");
        if key == OptionKey::DeviceType {
            assert_eq!(
                result,
                HandlerResult::Unknown,
                "{key:?}: \"100\" is not a device type"
            );
        } else {
            assert_ne!(result, HandlerResult::Unknown, "{key:?}");
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Switches
// ---------------------------------------------------------------------------------------------

/// A switch and what must hold once it is applied.
type SwitchCase = (&'static str, fn(&Config) -> bool);

/// A `--debug` letter and what must hold once it is applied.
type LetterCase = (char, fn(&Config) -> bool);

#[test]
fn every_switch_sets_its_flag_and_prints_nothing() {
    let cases: &[SwitchCase] = &[
        ("--raw", |c| c.decode.raw),
        ("--modeac", |c| c.decode.mode_ac),
        ("--modeac-auto", |c| c.decode.mode_ac_auto),
        ("--forward-mlat", |c| c.decode.forward_mlat),
        ("--forward-mlat-sbs", |c| c.decode.forward_mlat_sbs),
        ("--mlat", |c| c.decode.mlat),
        ("--onlyaddr", |c| c.decode.onlyaddr),
        ("--metric", |c| c.decode.metric),
        ("--gnss", |c| c.decode.use_gnss),
        ("--stats-range", |c| c.decode.stats_range_histo),
        ("--quiet", |c| c.decode.quiet),
        ("--dcfilter", |c| c.device.dc_filter),
        ("--enable-biastee", |c| c.device.biastee),
        ("--no-fix-df", |c| !c.decode.fix_df),
        ("--interactive", |c| c.decode.interactive),
        ("--stats", |c| c.decode.stats_display_interval == 1 << 60),
        ("--write-state-only-on-exit", |c| c.globe.state_only_on_exit),
        ("--write-json-globe-index", |c| c.json.json_globe_index),
        ("--write-receiver-id-json", |c| c.json.net_receiver_id_json),
        ("--write-json-gzip", |c| c.json.json_gzip),
        ("--write-binCraft-old", |c| c.json.enable_bin_gz),
        ("--db-file-lt", |c| c.json.json_longtype),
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
fn fix_no_fix_and_aggressive_share_one_field_and_the_last_wins() {
    assert_eq!(defaults().decode.nfix_crc, CrcFixMode::OneBit);
    let crc = |args: &[&str]| parsed_quietly(args).decode.nfix_crc;
    assert_eq!(crc(&["--no-fix"]), CrcFixMode::Off);
    assert_eq!(crc(&["--aggressive"]), CrcFixMode::TwoBit);
    assert_eq!(crc(&["--aggressive", "--no-fix"]), CrcFixMode::Off);
    assert_eq!(
        crc(&["--no-fix", "--aggressive", "--fix"]),
        CrcFixMode::OneBit
    );
}

#[test]
fn interactive_quiet_and_the_focus_options_share_two_fields() {
    let config = parsed_quietly(&["--interactive"]);
    assert!(config.decode.interactive && config.decode.quiet);

    let config = parsed_quietly(&["--interactive", "--no-interactive"]);
    assert!(!config.decode.interactive);
    assert!(
        config.decode.quiet,
        "readsb's --no-interactive leaves quiet"
    );

    let run = parse(&["--show-only=1", "--interactive"]);
    assert!(run.config.decode.interactive);
    let run = parse(&["--interactive", "--cpr-focus=1"]);
    assert!(!run.config.decode.interactive);
    let run = parse(&["--interactive", "--trace-focus=1"]);
    assert!(!run.config.decode.interactive);
    let run = parse(&["--interactive", "--leg-focus=1"]);
    assert!(
        run.config.decode.interactive,
        "--leg-focus leaves interactive"
    );
}

#[test]
fn no_interactive_also_clears_quiet_for_viewadsb_only() {
    let run = parse_as("viewadsb", &["--no-interactive"]);
    assert_eq!(run.outcome, ArgpOutcome::Parsed);
    assert!(!run.config.decode.interactive);
    assert!(!run.config.decode.quiet);

    let run = parse(&["--interactive", "--no-interactive"]);
    assert!(run.config.decode.quiet, "readsb leaves quiet alone");
}

#[test]
fn stats_sets_its_interval_only_while_it_is_unset() {
    let interval = |args: &[&str]| parsed_quietly(args).decode.stats_display_interval;
    assert_eq!(interval(&[]), 0);
    assert_eq!(interval(&["--stats"]), 1 << 60);
    assert_eq!(interval(&["--stats", "--stats-every=30"]), 30_000);
    assert_eq!(interval(&["--stats-every=30", "--stats"]), 30_000);
    assert_eq!(interval(&["--stats-every=4", "--stats"]), 10_000);
    assert_eq!(interval(&["--stats", "--stats"]), 1 << 60);
}

// ---------------------------------------------------------------------------------------------
// Settings
// ---------------------------------------------------------------------------------------------

#[test]
fn location_keeps_text_and_number_and_the_last_option_wins() {
    let config = parsed_quietly(&["--lat=5.5", "--lon", "-6.25"]);
    assert_eq!(config.receiver.f_user_lat.to_bits(), 5.5_f64.to_bits());
    assert_eq!(config.receiver.lat_string.as_deref(), Some(&b"5.5"[..]));
    assert_eq!(config.receiver.f_user_lon.to_bits(), (-6.25_f64).to_bits());
    assert_eq!(config.receiver.lon_string.as_deref(), Some(&b"-6.25"[..]));

    let config = parsed_quietly(&["--lat=abc", "--lon=1e1"]);
    assert_eq!(config.receiver.f_user_lat.to_bits(), 0.0_f64.to_bits());
    assert_eq!(config.receiver.lat_string.as_deref(), Some(&b"abc"[..]));
    assert_eq!(config.receiver.f_user_lon.to_bits(), 10.0_f64.to_bits());

    let config = parsed_quietly(&["--lat=1", "--lat=0x10", "--lat=5,5"]);
    assert_eq!(config.receiver.f_user_lat.to_bits(), 5.0_f64.to_bits());
    assert_eq!(config.receiver.lat_string.as_deref(), Some(&b"5,5"[..]));
    let config = parsed_quietly(&["--lat=0x10"]);
    assert_eq!(config.receiver.f_user_lat.to_bits(), 16.0_f64.to_bits());
    let config = parsed_quietly(&["--lon=nan"]);
    assert!(config.receiver.f_user_lon.is_nan());
}

#[test]
fn max_range_is_nautical_miles_in_metres() {
    let range = |arg: &str| parsed_quietly(&["--max-range", arg]).receiver.max_range;
    assert_eq!(range("300").to_bits(), 555_600.0_f64.to_bits());
    assert_eq!(range("0").to_bits(), 0.0_f64.to_bits());
    assert_eq!(range("abc").to_bits(), 0.0_f64.to_bits());
    assert_eq!(range("inf"), f64::INFINITY);
}

#[test]
fn interval_options_convert_seconds_to_milliseconds() {
    let ttl = |arg: &str| {
        parsed_quietly(&["--interactive-ttl", arg])
            .decode
            .interactive_display_ttl
    };
    assert_eq!(ttl("60"), 60_000);
    assert_eq!(ttl("0.5"), 500);
    assert_eq!(ttl("abc"), 0);
    assert_eq!(ttl("-2.9"), -2_900);

    let exit = |arg: &str| parsed_quietly(&["--auto-exit", arg]).decode.auto_exit;
    assert_eq!(exit("5"), 5_000);
    assert_eq!(exit("0"), 0);
    assert_eq!(exit("1.0009"), 1_000);

    let jaero = |arg: &str| {
        parsed_quietly(&["--jaero-timeout", arg])
            .receiver
            .track_expire_jaero
    };
    assert_eq!(jaero("33"), 1_980_000);
    assert_eq!(jaero("0.5"), 30_000);
}

#[test]
fn stats_every_rounds_half_to_even_to_ten_second_steps() {
    let interval = |arg: &str| {
        parsed_quietly(&["--stats-every", arg])
            .decode
            .stats_display_interval
    };
    assert_eq!(interval("30"), 30_000);
    assert_eq!(interval("15"), 20_000);
    assert_eq!(interval("25"), 20_000);
    assert_eq!(interval("35"), 40_000);
    assert_eq!(interval("5"), 10_000);
    assert_eq!(interval("4"), 10_000);
    assert_eq!(interval("0"), 10_000);
    assert_eq!(interval("abc"), 10_000);
    assert_eq!(interval("-30"), -30_000);
    assert_eq!(interval("-4"), 10_000);
}

#[test]
fn range_outline_hours_has_a_one_minute_floor_with_a_message() {
    let run = parse(&["--range-outline-hours=1"]);
    assert_eq!(run.config.json.range_outline_duration, 3_600_000);
    assert_eq!(stderr(&run), "");

    for arg in ["0.01", "0.0166", "0", "abc", "-5"] {
        let run = parse(&["--range-outline-hours", arg]);
        assert_eq!(run.config.json.range_outline_duration, 60_000, "{arg}");
        assert_eq!(
            stderr(&run),
            "--range-outline-hours too small, using minimum value 0.016\n",
            "{arg}"
        );
    }
    let run = parse(&["--range-outline-hours=0.017"]);
    assert_eq!(run.config.json.range_outline_duration, 61_200);
    assert_eq!(stderr(&run), "");
}

#[test]
fn preamble_threshold_is_clamped_to_40_through_400() {
    let threshold = |arg: &str| {
        parsed_quietly(&["--preamble-threshold", arg])
            .decode
            .preamble_threshold
    };
    assert_eq!(defaults().decode.preamble_threshold, 0);
    assert_eq!(threshold("58"), 58);
    assert_eq!(threshold("0"), 40);
    assert_eq!(threshold("abc"), 40);
    assert_eq!(threshold("-5"), 40);
    assert_eq!(threshold("401"), 400);
    assert_eq!(threshold("99999999999"), 400);
    assert_eq!(threshold("0x50"), 40, "strtoll base 10 reads the 0 of 0x50");
    assert_eq!(threshold("0050"), 50);
}

#[test]
fn freq_keeps_the_low_32_bits_of_strtoll() {
    let freq = |arg: &str| parsed_quietly(&["--freq", arg]).device.freq;
    assert_eq!(freq("1090000000"), 1_090_000_000);
    assert_eq!(freq("4294967296"), 0);
    assert_eq!(freq("2147483648"), i32::MIN);
    assert_eq!(freq("-1"), -1);
    assert_eq!(freq("abc"), 0);
    assert_eq!(freq("1e6"), 1);
}

#[test]
fn gain_stores_its_text_and_the_last_option_wins() {
    let config = parsed_quietly(&["--gain=auto", "--gain", "12.5"]);
    assert_eq!(config.device.gain_arg.as_deref(), Some(&b"12.5"[..]));
    assert_eq!(config.device.gain, defaults().device.gain);
    let config = parsed_quietly(&["--gain="]);
    assert_eq!(config.device.gain_arg.as_deref(), Some(&b""[..]));
}

#[test]
fn position_persistence_and_json_reliable_are_clamped() {
    let persistence = |arg: &str| {
        parsed_quietly(&["--position-persistence", arg])
            .receiver
            .position_persistence
    };
    assert_eq!(persistence("4"), 4);
    assert_eq!(persistence("-3"), 0);
    assert_eq!(persistence("abc"), 0);

    let reliable = |arg: &str| parsed_quietly(&["--json-reliable", arg]).json.json_reliable;
    assert_eq!(defaults().json.json_reliable, -13);
    assert_eq!(reliable("3"), 3);
    assert_eq!(reliable("-5"), -1);
    assert_eq!(reliable("-1"), -1);
    assert_eq!(reliable("9"), 4);
    assert_eq!(reliable("abc"), 0);
}

// ---------------------------------------------------------------------------------------------
// Filters
// ---------------------------------------------------------------------------------------------

#[test]
fn hex_address_options_keep_the_low_32_bits_and_echo_them() {
    let run = parse(&["--show-only=4840d6"]);
    assert_eq!(run.config.decode.show_only, 0x0048_40d6);
    assert!(run.config.decode.decode_all && run.config.decode.quiet);
    assert!(!run.config.decode.interactive);
    assert_eq!(stderr(&run), "show-only: 4840d6\n");

    let run = parse(&["--show-only", "-12"]);
    assert_eq!(run.config.decode.show_only, 0xffff_ffee);
    assert_eq!(stderr(&run), "show-only: ffffffee\n");

    let run = parse(&["--show-only=abcdefabc", "--show-only=zz"]);
    assert_eq!(run.config.decode.show_only, 0);
    assert_eq!(stderr(&run), "show-only: bcdefabc\nshow-only: 000000\n");

    let run = parse(&["--process-only=0x4840d6"]);
    assert_eq!(run.config.decode.process_only, 0x0048_40d6);
    assert_eq!(stderr(&run), "process-only: 4840d6\n");
    assert!(!run.config.decode.decode_all);

    let run = parse(&["--trace-focus=ABC"]);
    assert_eq!(run.config.debug.trace_focus, 0xabc);
    assert_eq!(stderr(&run), "trace_focus = 000abc\n");

    let run = parse(&["--cpr-focus", "1ffffffff"]);
    assert_eq!(run.config.debug.cpr_focus, 0xffff_ffff);
    assert_eq!(stderr(&run), "cpr_focus = ffffffff\n");

    let run = parse(&["--leg-focus=7"]);
    assert_eq!(run.config.debug.leg_focus, 7);
    assert_eq!(stderr(&run), "leg_focus = 000007\n");
}

#[test]
fn receiver_focus_reads_sixteen_characters_skipping_dashes() {
    let focus = |arg: &str| {
        let run = parse(&["--receiver-focus", arg]);
        (run.config.debug.receiver_focus, stderr(&run))
    };
    assert_eq!(
        focus("01234567-89ab-cdef-0123-456789abcdef"),
        (
            0x0123_4567_89ab_cdef,
            "receiver_focus = 0123456789abcdef\n".to_owned()
        )
    );
    assert_eq!(focus("--12-3").0, 0xffff_ffff_ffff_fedd);
    assert_eq!(focus("0x1f").0, 31);
    assert_eq!(focus("").0, 0);
    assert_eq!(focus("zz").0, 0);
    assert_eq!(focus("ffffffffffffffffff").0, u64::MAX);
    assert_eq!(
        focus("1234567890abcdef0123").0,
        0x1234_5678_90ab_cdef,
        "only 16 characters are read"
    );
}

#[test]
fn filter_df_builds_a_bitset_and_truncates_its_argv_element() {
    let run = parse(&["--filter-DF=11,17"]);
    assert_eq!(run.config.decode.filter_df, 1);
    assert_eq!(run.config.decode.filter_df_bitset, 1 << 11 | 1 << 17);
    assert_eq!(stderr(&run), "filter-DF: 11\n");
    assert_eq!(element(&run, 1), "--filter-DF=11");

    let run = parse(&["--filter-DF", "11,17", "x"]);
    assert_eq!(run.outcome, ArgpOutcome::Failed);
    assert_eq!(run.config.decode.filter_df_bitset, 1 << 11 | 1 << 17);
    assert_eq!(element(&run, 1), "--filter-DF");
    assert_eq!(element(&run, 2), "11");
    assert_eq!(element(&run, 3), "x");

    let run = parse(&["--filter-DF=,11,x,17"]);
    assert_eq!(run.config.decode.filter_df_bitset, 1 << 11 | 1 << 17);
    assert_eq!(stderr(&run), "filter-DF: ,11\n");
    assert_eq!(element(&run, 1), "--filter-DF=,11");

    let run = parse(&["--filter-DF=17"]);
    assert_eq!(element(&run, 1), "--filter-DF=17");
    assert_eq!(stderr(&run), "filter-DF: 17\n");
}

#[test]
fn filter_df_ignores_values_outside_a_df_and_skips_bad_tokens() {
    // A DF is a 5 bit field, so only 0..32 sets a bit; every other accepted
    // token is still counted against the 32-token limit but sets nothing.
    // (Before readsb `a20dff7` the shift was C's undefined `1 << dfs[i]`, which
    // both supported targets took modulo 32, so 32 set bit 0 and -1 set bit 31.)
    let bitset = |arg: &str| parse(&["--filter-DF", arg]).config.decode.filter_df_bitset;
    assert_eq!(bitset("32,33,-1"), 0);
    assert_eq!(bitset("33"), 0);
    assert_eq!(bitset("-1"), 0);
    assert_eq!(bitset("0,31"), 1 << 0 | 1 << 31);
    assert_eq!(bitset("x"), 0);
    assert_eq!(bitset("11abc, 17"), 1 << 11 | 1 << 17);
    assert_eq!(bitset("0x11"), 1);
    assert_eq!(bitset(",,,"), 0);
    // 2^32 used to shift by its low 32 bits, which are zero, and set bit 0.
    assert_eq!(bitset("4294967296"), 0);

    let run = parse(&["--filter-DF="]);
    assert_eq!(run.config.decode.filter_df, 1);
    assert_eq!(run.config.decode.filter_df_bitset, 0);
    assert_eq!(stderr(&run), "filter-DF: \n");
}

#[test]
fn filter_df_takes_at_most_128_tokens_and_resets_on_every_use() {
    let many = format!("{}2", "1,".repeat(128));
    assert_eq!(bitset_of(&many), 2, "the 129th token is not read");
    let many = format!("{}2", "x,".repeat(200));
    assert_eq!(bitset_of(&many), 4, "a rejected token does not count");

    let run = parse(&["--filter-DF=11", "--filter-DF=17"]);
    assert_eq!(run.config.decode.filter_df_bitset, 1 << 17);
    assert_eq!(stderr(&run), "filter-DF: 11\nfilter-DF: 17\n");
    let run = parse(&["--filter-DF=11", "--filter-DF="]);
    assert_eq!(run.config.decode.filter_df, 1);
    assert_eq!(run.config.decode.filter_df_bitset, 0);
}

fn bitset_of(arg: &str) -> u32 {
    parse(&["--filter-DF", arg]).config.decode.filter_df_bitset
}

// ---------------------------------------------------------------------------------------------
// Output options
// ---------------------------------------------------------------------------------------------

#[test]
fn path_options_store_their_text_and_the_last_option_wins() {
    let text = |value: &[u8]| Some(value.to_vec());
    let config = parsed_quietly(&[
        "--write-json=/a",
        "--write-json",
        "/b",
        "--write-prom=/p",
        "--write-globe-history=/g",
        "--write-state=/s",
        "--heatmap-dir=/h",
        "--full-trace-dir=/f",
    ]);
    assert_eq!(config.json.json_dir, text(b"/b"));
    assert_eq!(config.json.prom_file, text(b"/p"));
    assert_eq!(config.globe.globe_history_dir, text(b"/g"));
    assert_eq!(config.globe.state_parent_dir, text(b"/s"));
    assert_eq!(config.globe.heatmap_dir, text(b"/h"));
    assert_eq!(config.globe.full_trace_dir, text(b"/f"));
    let config = parsed_quietly(&["--write-json="]);
    assert_eq!(config.json.json_dir, text(b""));
}

#[test]
fn db_file_has_a_magic_value_and_two_ways_to_disable() {
    let db = |args: &[&str]| parsed_quietly(args).json.db_file;
    let tar = Some(b"/usr/local/share/tar1090/git-db/aircraft.csv.gz".to_vec());
    assert_eq!(db(&["--db-file=tar1090"]), tar);
    assert_eq!(db(&["--db-file=none"]), None);
    assert_eq!(db(&["--db-file="]), None);
    assert_eq!(db(&["--db-file=x.csv.gz"]), Some(b"x.csv.gz".to_vec()));
    assert_eq!(db(&["--db-file=TAR1090"]), Some(b"TAR1090".to_vec()));
    assert_eq!(db(&["--db-file=None"]), Some(b"None".to_vec()));
    assert_eq!(db(&["--db-file=x", "--db-file=none"]), None);
    assert_eq!(db(&["--db-file=none", "--db-file=x"]), Some(b"x".to_vec()));
}

#[test]
fn write_state_every_below_59_seconds_prints_and_exits_1() {
    let run = parse(&["--write-state-every=60"]);
    assert_eq!(run.outcome, ArgpOutcome::Parsed);
    assert_eq!(run.config.globe.state_write_interval, 60_000);
    assert_eq!(stderr(&run), "");
    assert_eq!(
        parse(&["--write-state-every=59"])
            .config
            .globe
            .state_write_interval,
        59_000
    );
    assert_eq!(
        parse(&["--write-state-every=59.5"]).outcome,
        ArgpOutcome::Parsed
    );

    for arg in ["58.9", "0", "abc", "", "-100"] {
        let run = parse(&["--write-state-every", arg, "--lat=1"]);
        assert_eq!(run.outcome, ArgpOutcome::Exit(1), "{arg:?}");
        assert_eq!(
            stderr(&run),
            format!("ERROR: --write-state-every less than 60 seconds (specified: {arg})\n")
        );
        assert_eq!(
            run.config.receiver.lat_string,
            defaults().receiver.lat_string,
            "options after it never run"
        );
    }
}

#[test]
fn heatmap_changes_its_interval_only_for_a_positive_number() {
    let default_interval = defaults().globe.heatmap_interval;
    let heatmap = |args: &[&str]| {
        let config = parsed_quietly(args);
        (config.globe.heatmap, config.globe.heatmap_interval)
    };
    assert_eq!(heatmap(&["--heatmap=5"]), (true, 5_000));
    assert_eq!(heatmap(&["--heatmap=0.5"]), (true, 500));
    assert_eq!(heatmap(&["--heatmap=abc"]), (true, default_interval));
    assert_eq!(heatmap(&["--heatmap=0"]), (true, default_interval));
    assert_eq!(heatmap(&["--heatmap=-5"]), (true, default_interval));
    assert_eq!(heatmap(&["--heatmap=5", "--heatmap=-1"]), (true, 5_000));
    assert_eq!(heatmap(&["--heatmap=5", "--heatmap=7"]), (true, 7_000));
    assert_eq!(heatmap(&["--heatmap=nan"]), (true, default_interval));
}

#[test]
fn dump_beast_splits_on_commas_and_enables_networking() {
    let before = defaults();
    assert!(!before.net.net);
    let dump = |arg: &str| parsed_quietly(&["--dump-beast", arg]);

    let config = dump("/d,5,6");
    assert_eq!(config.json.dump_beast_dir.as_deref(), Some(&b"/d"[..]));
    assert_eq!(config.json.dump_interval, 5);
    assert_eq!(config.json.dump_compression_level, 6);
    assert!(config.net.net);

    let config = dump("/d");
    assert_eq!(config.json.dump_beast_dir.as_deref(), Some(&b"/d"[..]));
    assert_eq!(config.json.dump_interval, before.json.dump_interval);
    assert_eq!(
        config.json.dump_compression_level,
        before.json.dump_compression_level
    );
    assert!(config.net.net);

    let config = dump("");
    assert_eq!(config.json.dump_beast_dir.as_deref(), Some(&b""[..]));
    assert!(config.net.net);

    let config = dump("/d,,300,9");
    assert_eq!(config.json.dump_interval, 0);
    assert_eq!(config.json.dump_compression_level, 44, "300 as int8_t");
    let config = dump(",7");
    assert_eq!(config.json.dump_beast_dir.as_deref(), Some(&b""[..]));
    assert_eq!(config.json.dump_interval, 7);

    let config = parsed_quietly(&["--dump-beast=/a,5,6", "--dump-beast=/b"]);
    assert_eq!(config.json.dump_beast_dir.as_deref(), Some(&b"/b"[..]));
    assert_eq!(
        config.json.dump_interval, 5,
        "a missing field keeps the value"
    );
}

#[test]
fn json_values_follow_their_c_conversions() {
    let json = |option: &str, arg: &str| parsed_quietly(&[option, arg]).json;
    assert_eq!(json("--write-json-every", "1").json_interval, 1_000);
    assert_eq!(json("--write-json-every", "0.05").json_interval, 100);
    assert_eq!(json("--write-json-every", "-3").json_interval, 100);
    assert_eq!(json("--write-json-every", "0.2").json_interval, 200);
    assert_eq!(json("--write-json-every", "abc").json_interval, 100);

    assert_eq!(
        json("--json-location-accuracy", "2").json_location_accuracy,
        2
    );
    assert_eq!(
        json("--json-location-accuracy", "256").json_location_accuracy,
        0
    );
    assert_eq!(
        json("--json-location-accuracy", "130").json_location_accuracy,
        -126
    );
    assert_eq!(
        json("--json-location-accuracy", "-1").json_location_accuracy,
        -1
    );

    assert_eq!(json("--write-json-binCraft-only", "2").only_bin, 2);
    assert_eq!(json("--write-json-binCraft-only", "128").only_bin, -128);

    assert!(json("--json-separate-alt-ground", "1").json_separate_ground);
    assert!(json("--json-separate-alt-ground", "-7").json_separate_ground);
    assert!(!json("--json-separate-alt-ground", "0").json_separate_ground);
    assert!(!json("--json-separate-alt-ground", "abc").json_separate_ground);

    assert_eq!(
        json("--json-trace-interval", "30").json_trace_interval,
        30_000
    );
    assert_eq!(
        json("--json-trace-interval", "-5").json_trace_interval,
        -5_000
    );
    assert_eq!(
        json("--json-trace-interval", "0.0004").json_trace_interval,
        0
    );
}

#[test]
fn trace_hist_only_and_ac_hash_bits_follow_their_c_conversions() {
    let hist = |arg: &str| {
        parsed_quietly(&["--json-trace-hist-only", arg])
            .globe
            .trace_hist_only
    };
    assert_eq!(hist("8"), 8);
    assert_eq!(hist("255"), -1);
    assert_eq!(hist("128"), -128);
    assert_eq!(hist("abc"), 0);

    let bits = |arg: &str| {
        let globe = parsed_quietly(&["--ac-hash-bits", arg]).globe;
        (globe.ac_hash_bits, globe.ac_buckets)
    };
    assert_eq!(bits("14"), (14, 16_384));
    assert_eq!(bits("8"), (8, 256));
    assert_eq!(bits("3"), (8, 256));
    assert_eq!(bits("abc"), (8, 256));
    assert_eq!(bits("24"), (24, 1 << 24));
    assert_eq!(bits("30"), (24, 1 << 24));
    assert_eq!(bits("-1"), (8, 256));
}

// ---------------------------------------------------------------------------------------------
// --snip
// ---------------------------------------------------------------------------------------------

#[test]
fn snip_ends_parsing_with_its_level() {
    assert_eq!(parse(&["--snip=5"]).outcome, ArgpOutcome::Snip(5));
    assert_eq!(parse(&["--snip", "abc"]).outcome, ArgpOutcome::Snip(0));
    assert_eq!(parse(&["--snip=-3"]).outcome, ArgpOutcome::Snip(-3));
    let run = parse(&["--show-only=1", "--snip=3", "--bogus"]);
    assert_eq!(
        run.outcome,
        ArgpOutcome::Snip(3),
        "later options are never read"
    );
    assert_eq!(stderr(&run), "show-only: 000001\n");
    assert_eq!(run.config.decode.show_only, 1);
}

// ---------------------------------------------------------------------------------------------
// --debug
// ---------------------------------------------------------------------------------------------

#[test]
fn every_debug_letter_sets_its_flag() {
    let cases: &[LetterCase] = &[
        ('n', |c| c.debug.debug_net),
        ('N', |c| c.debug.debug_nextra),
        ('P', |c| c.debug.debug_cpr),
        ('R', |c| c.debug.debug_receiver),
        ('S', |c| c.debug.debug_speed_check),
        ('G', |c| c.debug.debug_garbage),
        ('t', |c| c.debug.debug_trace_alloc),
        ('T', |c| c.debug.debug_trace_count),
        ('K', |c| c.debug.debug_sample_counter),
        ('O', |c| c.debug.debug_rough_receiver_location),
        ('U', |c| c.debug.debug_db_json),
        ('a', |c| c.debug.debug_api),
        ('C', |c| c.debug.debug_recent),
        ('s', |c| c.debug.debug_squawk),
        ('p', |c| c.debug.debug_ping),
        ('c', |c| c.debug.debug_callsign),
        ('g', |c| c.debug.debug_nogps),
        ('u', |c| c.debug.debug_uuid),
        ('m', |c| c.debug.debug_max_range),
        ('r', |c| c.debug.debug_remove_stale_duration),
        ('X', |c| c.debug.debug_receiver_range_limit),
        ('v', |c| c.debug.verbose),
        ('Y', |c| c.debug.debug_yeet),
        ('7', |c| c.debug.debug_7700),
        ('D', |c| c.debug.debug_send_uuid),
        ('d', |c| c.debug.debug_no_discard),
        ('y', |c| c.debug.debug_position_timing),
    ];
    let before = defaults();
    for (letter, applied) in cases {
        assert!(!applied(&before), "{letter} is already applied by default");
        let run = parse(&[&format!("--debug={letter}")]);
        assert_eq!(run.outcome, ArgpOutcome::Parsed);
        assert!(applied(&run.config), "{letter}");
        assert_eq!(stderr(&run), "", "{letter}");
    }
    assert_eq!(cases.len() + 2, 29, "A and b are checked below");
}

#[test]
fn debug_a_and_b_have_side_effects() {
    let run = parse(&["--debug=A"]);
    assert!(run.config.debug.debug_acas);
    assert_eq!(stderr(&run), "debug_ACAS enabled!\n");
    let run = parse(&["--debug=AA", "--debug", "A"]);
    assert_eq!(stderr(&run), "debug_ACAS enabled!\n".repeat(3));

    let before = defaults();
    assert!(!before.decode.decode_all);
    let run = parse(&["--debug=b"]);
    assert!(run.config.debug.debug_bogus && run.config.decode.decode_all);
    assert_eq!(stderr(&run), "");
}

#[test]
fn debug_flags_accumulate_and_unknown_letters_warn_per_byte() {
    let run = parse(&["--debug=n", "--debug=P", "--debug=nS"]);
    assert!(run.config.debug.debug_net);
    assert!(run.config.debug.debug_cpr);
    assert!(run.config.debug.debug_speed_check);
    assert_eq!(stderr(&run), "");

    let run = parse(&["--debug=nXz?"]);
    assert!(run.config.debug.debug_net && run.config.debug.debug_receiver_range_limit);
    assert_eq!(
        stderr(&run),
        "Unknown debugging flag: z\nUnknown debugging flag: ?\n"
    );

    let run = parse(&["--debug="]);
    assert_eq!(run.outcome, ArgpOutcome::Parsed);
    assert_eq!(stderr(&run), "");

    let run = parse(&["--debug=\u{e9}"]);
    assert_eq!(
        run.console.err,
        b"Unknown debugging flag: \xc3\nUnknown debugging flag: \xa9\n"
    );
}

// ---------------------------------------------------------------------------------------------
// --devel
// ---------------------------------------------------------------------------------------------

/// A `--devel` flag keyword and what must hold afterwards.
type FlagCase = (&'static str, fn(&Config) -> bool);

/// The 24 flag keywords.
fn devel_flag_cases() -> Vec<FlagCase> {
    vec![
        ("legacy_history", |c| c.debug.legacy_history),
        ("readProxy", |c| c.debug.read_proxy),
        ("beast_forward_noforward", |c| {
            c.debug.beast_forward_noforward
        }),
        ("beast_set_noforward_timestamp", |c| {
            c.debug.beast_set_noforward_timestamp
        }),
        ("ifile_no_synthetic", |c| c.debug.ifile_no_synthetic),
        ("sbs_extra_fields", |c| c.debug.sbs_extra_fields),
        ("json_age_fields", |c| c.debug.json_age_fields),
        ("beast_dated_dirs", |c| c.debug.beast_dated_dirs),
        ("accept_synthetic", |c| c.debug.dump_accept_synthetic_now),
        ("ignore_synthetic", |c| c.debug.dump_ignore_synthetic_now),
        ("dump_reduce", |c| c.debug.dump_reduce),
        ("incrementId", |c| c.debug.increment_id),
        ("debugPlanefinder", |c| c.debug.debug_planefinder),
        ("debugFlush", |c| c.debug.debug_flush),
        ("omitGlobeFiles", |c| c.debug.omit_globe_files),
        ("disableAcasCsv", |c| !c.debug.enable_acas_csv),
        ("disableAcasJson", |c| !c.debug.enable_acas_json),
        ("enableClientsJson", |c| c.debug.enable_clients_json),
        ("tar1090NoGlobe", |c| c.debug.tar1090_no_globe),
        ("provokeSegfault", |c| c.debug.debug_provoke_segfault),
        ("debugGPS", |c| c.debug.debug_gps),
        ("debugSerial", |c| c.debug.debug_serial),
        ("debugZstd", |c| c.debug.debug_zstd),
        ("disableZstd", |c| {
            !c.debug.enable_zstd && c.json.enable_bin_gz
        }),
    ]
}

#[test]
fn every_devel_flag_keyword_sets_its_flag_regardless_of_case_and_value() {
    let before = defaults();
    let cases = devel_flag_cases();
    assert_eq!(cases.len(), 24);
    for (keyword, applied) in cases {
        assert!(!applied(&before), "{keyword} is already applied by default");
        for argument in [
            keyword.to_owned(),
            keyword.to_uppercase(),
            keyword.to_lowercase(),
            format!("{keyword},7"),
            format!("{keyword},"),
        ] {
            let run = parse(&[&format!("--devel={argument}")]);
            assert_eq!(run.outcome, ArgpOutcome::Parsed);
            assert!(applied(&run.config), "{argument}");
            let expected = if keyword == "dump_reduce" {
                "Modes.dump_reduce: 1\n"
            } else {
                ""
            };
            assert_eq!(stderr(&run), expected, "{argument}");
        }
    }
}

#[test]
fn devel_valued_keywords_need_a_value_and_convert_it_as_c_does() {
    let debug = |argument: &str| parsed_quietly(&["--devel", argument]).debug;
    let before = defaults().debug;

    let ping = debug("ping_reject,101");
    assert_eq!((ping.ping_reject, ping.ping_reduce), (101, 50));
    let ping = debug("ping_reject,-101");
    assert_eq!((ping.ping_reject, ping.ping_reduce), (-101, -50));
    assert_eq!(debug("ping_reject").ping_reject, before.ping_reject);
    assert_eq!(debug("ping_reject,").ping_reject, 0);

    assert_eq!(debug("log_usb_jitter,9").log_usb_jitter, 9);
    assert_eq!(debug("traceLast,128").trace_last_max, 128);
    assert_eq!(debug("traceLast").trace_last_max, before.trace_last_max);
    assert_eq!(debug("beforeLandHighRes,64").before_land_high_res, 64);
    assert_eq!(debug("ingestLimitRate,1").ingest_limit_rate, 1);
    assert_eq!(
        debug("ingestLimitPositionRate,2").ingest_limit_position_rate,
        2
    );
    assert_eq!(debug("sbs_override_squawk,7700").sbs_override_squawk, 7700);
    assert_eq!(debug("sbs_override_squawk,abc").sbs_override_squawk, 0);

    assert_eq!(
        debug("afterGroundTransitionHighRes,5").after_ground_transition_high_res,
        5_000
    );
    assert_eq!(
        debug("afterGroundTransitionHighRes,4294967").after_ground_transition_high_res,
        -296,
        "4294967000 does not fit an int"
    );
    assert_eq!(
        debug("afterGroundTransitionHighRes,5000000").after_ground_transition_high_res,
        705_032_704,
        "5000000000 keeps its low 32 bits"
    );
    assert_eq!(debug("mlatForceInterval,2.5").mlat_force_interval, 2_500);
    assert_eq!(
        debug("mlatForceDistance,1.5").mlat_force_distance.to_bits(),
        1_500.0_f64.to_bits()
    );
    assert_eq!(
        debug("messageRateMult,1.5").message_rate_mult.to_bits(),
        1.5_f32.to_bits()
    );
    assert!(debug("messageRateMult,nan").message_rate_mult.is_nan());
    assert_eq!(
        debug("messageRateMult,1e300").message_rate_mult,
        f32::INFINITY
    );
}

#[test]
fn devel_forward_min_messages_and_last_status_echo_their_value() {
    let run = parse(&["--devel=forwardMinMessages,5"]);
    assert_eq!(run.config.debug.net_forward_min_messages, 5);
    assert_eq!(stderr(&run), "forwardMinMessages: 5\n");
    let run = parse(&["--devel=forwardMinMessages,-1"]);
    assert_eq!(run.config.debug.net_forward_min_messages, u32::MAX);
    assert_eq!(stderr(&run), "forwardMinMessages: 4294967295\n");
    let run = parse(&["--devel=forwardMinMessages"]);
    assert_eq!(stderr(&run), "");

    let run = parse(&["--devel=lastStatus,5"]);
    assert_eq!(run.config.debug.debug_last_status, 5);
    assert_eq!(stderr(&run), "lastStatus: 5\n");
    let run = parse(&["--devel=lastStatus,200"]);
    assert_eq!(run.config.debug.debug_last_status, -56);
    assert_eq!(stderr(&run), "lastStatus: -56\n");
    let run = parse(&["--devel=LASTSTATUS"]);
    assert_eq!(run.config.debug.debug_last_status, 1);
    assert_eq!(stderr(&run), "");
    let run = parse(&["--devel=lastStatus,"]);
    assert_eq!(run.config.debug.debug_last_status, 0);
    assert_eq!(stderr(&run), "lastStatus: 0\n");
}

#[test]
fn devel_api_threads_and_log_ppm_have_optional_values() {
    let before = defaults();
    let run = parse(&["--devel=apiThreads,4"]);
    assert_eq!(run.config.api.api_thread_count, 4);
    let run = parse(&["--devel=apiThreads"]);
    assert_eq!(run.config.api.api_thread_count, before.api.api_thread_count);

    let ppm = |argument: &str| parsed_quietly(&["--devel", argument]).debug.devel_log_ppm;
    assert_eq!(ppm("log_ppm,50"), 50);
    assert_eq!(ppm("log_ppm"), -1);
    assert_eq!(ppm("log_ppm,0"), -1);
    assert_eq!(ppm("log_ppm,abc"), -1);
    assert_eq!(ppm("log_ppm,-3"), -3);
    let config = parsed_quietly(&["--devel=log_ppm,50", "--devel=log_ppm"]);
    assert_eq!(config.debug.devel_log_ppm, 50, "no value keeps the set one");
}

#[test]
fn devel_ignores_unknown_keywords_and_extra_fields_and_accumulates() {
    let before = defaults();
    for argument in [
        "",
        "nosuchthing",
        ",5",
        "a,,b",
        "legacy",
        "legacy_historyx,1",
    ] {
        let run = parse(&[&format!("--devel={argument}")]);
        assert_eq!(run.outcome, ArgpOutcome::Parsed, "{argument:?}");
        assert_eq!(stderr(&run), "", "{argument:?}");
        assert_eq!(run.config, before, "{argument:?}");
    }
    let run = parse(&["--devel=lastStatus,5,6,7"]);
    assert_eq!(run.config.debug.debug_last_status, 5);
    assert_eq!(
        stderr(&run),
        "lastStatus: 5\n",
        "fields after the value are ignored"
    );
    let config = parsed_quietly(&["--devel=legacy_history", "--devel=debugGPS", "--devel=x"]);
    assert!(config.debug.legacy_history && config.debug.debug_gps);
    let config = parsed_quietly(&["--devel=traceLast,1", "--devel=traceLast,2"]);
    assert_eq!(config.debug.trace_last_max, 2);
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

/// Runs the vectors, reports the counts, and returns the verdict from the calling test. A macro, so
/// the `eprintln!` sits in the test function itself, where `allow-print-in-tests` applies.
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
    }
    vectors
}

/// Values for the options that read a number with `atof`, `atoi`, or `strtoll`: valid, signed,
/// fractional, hex, exponent, non-numeric, empty, `nan`/`inf`, overflowing, and around the 8, 16,
/// and 32 bit boundaries.
const NUMBERS: &[&str] = &[
    "0",
    "1",
    "5",
    "-5",
    "10",
    "15",
    "25",
    "0.5",
    "-0.5",
    "1e1",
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
    "9999999999999",
    "  7",
    "5,5",
    "1e-3",
    "3.999",
    "59",
    "58.9",
    "59.5",
    "60",
    "0.0166",
    "0.016",
    "0.017",
    "2147483647",
    "2147483648",
    "-2147483649",
    "4294967296",
    "255",
    "256",
    "128",
    "-129",
    "99999999999999999999",
    "1e19",
    "-1e19",
    "9.3e18",
    "9.3e14",
    "0x7fffffff",
    "1e400",
    "+3",
    "- 3",
    "40",
    "400",
    "401",
    "14",
    "24",
    "25.5",
    "100",
    "0.1",
    "0.2",
];

/// Values for the hex address options.
const HEX_VALUES: &[&str] = &[
    "0",
    "abc123",
    "ABC123",
    "0x4840d6",
    "zz",
    "",
    "-12",
    "abcdefabc",
    "ffffffff",
    "100000000",
    "1ffffffff",
    "-1",
    "  4840d6",
    "4840D6xyz",
    "0x",
    "0X1F",
    "8000000000000000",
    "fffffffffffffffff",
    "7fffffffffffffff",
    "0b101",
    "+4840d6",
];

#[test]
fn differential_numeric_options() -> Result<(), String> {
    let harness = harness_or_skip!();
    let vectors = option_values(
        &[
            "--lat",
            "--lon",
            "--max-range",
            "--interactive-ttl",
            "--preamble-threshold",
            "--auto-exit",
            "--stats-every",
            "--range-outline-hours",
            "--freq",
            "--jaero-timeout",
            "--position-persistence",
        ],
        NUMBERS,
        8,
    );
    run_vectors!("numeric options", harness, vectors)
}

#[test]
fn differential_output_numeric_options() -> Result<(), String> {
    let harness = harness_or_skip!();
    let vectors = option_values(
        &[
            "--write-state-every",
            "--heatmap",
            "--write-json-every",
            "--json-location-accuracy",
            "--ac-hash-bits",
            "--json-trace-interval",
            "--json-trace-hist-only",
            "--write-json-binCraft-only",
            "--json-reliable",
            "--json-separate-alt-ground",
        ],
        NUMBERS,
        8,
    );
    run_vectors!("output numeric options", harness, vectors)
}

#[test]
fn differential_hex_and_focus_options() -> Result<(), String> {
    let harness = harness_or_skip!();
    let mut vectors = option_values(
        &[
            "--show-only",
            "--process-only",
            "--cpr-focus",
            "--trace-focus",
            "--leg-focus",
        ],
        HEX_VALUES,
        6,
    );
    vectors.extend(option_values(
        &["--receiver-focus"],
        &[
            "0123456789abcdef",
            "01234567-89ab-cdef-0123-456789abcdef",
            "--12-3",
            "0x1f",
            "",
            "-",
            "--",
            "abc",
            "zz",
            "ffffffffffffffff",
            "12345678901234567",
            "1234567890abcdef0123456789",
            "a-b-c-d-e-f",
            "-0123456789abcdef",
            "0123456789abcde-f",
            "0123456789abcdef-",
            "xyz",
            "  12",
            "-5",
            "1-2-3-4-5-6-7-8-9-a-b-c-d-e-f-0-1-2",
        ],
        20,
    ));
    run_vectors!("hex and focus options", harness, vectors)
}

#[test]
fn differential_filter_df() -> Result<(), String> {
    let harness = harness_or_skip!();
    let many = format!("{}2", "1,".repeat(128));
    let rejected = format!("{}2", "x,".repeat(200));
    let values = [
        "11",
        "11,17",
        "11,17,20",
        "17,11",
        "0",
        "1",
        "31",
        "32",
        "33",
        "63",
        "64",
        "-1",
        "-32",
        "-33",
        "32,33,-1",
        "",
        ",",
        ",,,",
        ",11",
        ",11,x,17",
        "11,",
        "11,,17",
        "x",
        "x,11",
        "11abc",
        "11abc,17",
        " 17",
        "11, 17",
        "0x11",
        "4294967296",
        "4294967297",
        "9223372036854775807",
        "9223372036854775808",
        "99999999999999999999",
        "-99999999999999999999",
        "+5",
        "1e1",
        "17.9",
        many.as_str(),
        rejected.as_str(),
    ];
    let mut vectors = option_values(&["--filter-DF"], &values, values.len());
    vectors.push(readsb(&["--filter-DF=11,17", "--bogus"]));
    vectors.push(readsb(&["--filter-DF", "11,17", "stray"]));
    vectors.push(readsb(&["stray", "--filter-DF=11,17", "--lat=1"]));
    vectors.push(readsb(&[
        "--lat=1",
        "--filter-DF",
        ",11,17",
        "x",
        "--lon=2",
    ]));
    vectors.push(readsb(&["--filter-DF=11", "--filter-DF=17"]));
    vectors.push(readsb(&["--filter-DF=11,17", "--filter-DF="]));
    vectors.push(readsb(&["--filter-DF=", "--filter-DF=11,17,20"]));
    vectors.push(readsb(&[
        "--filter-DF=1,2",
        "--filter-DF",
        "3,4",
        "--quiet",
    ]));
    vectors.push(readsb(&["--filter-DF=17", "--no-such"]));
    vectors.push(readsb(&["--filter-DF=1,2", "--filter-DF=3,4", "--no-such"]));
    run_vectors!("filter-DF", harness, vectors)
}

#[test]
fn differential_debug() -> Result<(), String> {
    let harness = harness_or_skip!();
    let mut vectors = Vec::new();
    for byte in 0x21_u8..=0x7e {
        let letter = char::from(byte);
        vectors.push(readsb(&[&format!("--debug={letter}")]));
    }
    for argument in [
        "",
        "nNPRSGtTKOUAaCspcgubmrXvY7Dpdy",
        "nXz?",
        "AAA",
        "\u{e9}",
        "n N",
        "bA",
        "  ",
        "yDd7",
    ] {
        vectors.push(readsb(&[&format!("--debug={argument}")]));
        vectors.push(readsb(&["--debug", argument]));
    }
    vectors.push(readsb(&["--debug=n", "--debug=P", "--debug=nS"]));
    vectors.push(readsb(&["--debug=b", "--debug=P"]));
    vectors.push(readsb(&["--debug=A", "--debug=z", "--debug=A"]));
    vectors.push(readsb(&["--debug=zz", "--bogus"]));
    vectors.push(readsb(&["--debug=n", "stray"]));
    vectors.push(readsb(&["--debug"]));
    run_vectors!("debug", harness, vectors)
}

#[test]
fn differential_devel() -> Result<(), String> {
    let harness = harness_or_skip!();
    let flag_keywords: Vec<&str> = devel_flag_cases().iter().map(|(name, _)| *name).collect();
    let valued_keywords = [
        "lastStatus",
        "apiThreads",
        "log_ppm",
        "ping_reject",
        "log_usb_jitter",
        "traceLast",
        "beforeLandHighRes",
        "afterGroundTransitionHighRes",
        "ingestLimitRate",
        "ingestLimitPositionRate",
        "sbs_override_squawk",
        "messageRateMult",
        "mlatForceInterval",
        "mlatForceDistance",
        "forwardMinMessages",
    ];
    let suffixes = [
        "",
        ",",
        ",1",
        ",-1",
        ",0",
        ",abc",
        ",1.5",
        ",2147483648",
        ",4294967295",
        ",4294967296",
        ",300",
        ",-129",
        ",nan",
        ",inf",
        ",1e300",
        ",1e30",
        ",-1e30",
        ",0x10",
        ",5,6",
        ",,1",
    ];
    let mut vectors = Vec::new();
    for keyword in flag_keywords.iter().chain(valued_keywords.iter()) {
        for suffix in suffixes {
            vectors.push(readsb(&[&format!("--devel={keyword}{suffix}")]));
        }
        vectors.push(readsb(&[&format!("--devel={}", keyword.to_uppercase())]));
        vectors.push(readsb(&[&format!("--devel={},7", keyword.to_lowercase())]));
        vectors.push(readsb(&["--devel", &format!("{keyword},3")]));
    }
    for argument in [
        "",
        "nosuchthing",
        ",5",
        "a,,b",
        "legacy",
        "legacy_historyx,1",
        " lastStatus,1",
    ] {
        vectors.push(readsb(&[&format!("--devel={argument}")]));
    }
    vectors.push(readsb(&[
        "--devel=legacy_history",
        "--devel=debugGPS",
        "--devel=x",
    ]));
    vectors.push(readsb(&["--devel=traceLast,1", "--devel=traceLast,2"]));
    vectors.push(readsb(&["--devel=log_ppm,50", "--devel=log_ppm"]));
    vectors.push(readsb(&["--devel=disableZstd", "--write-binCraft-old"]));
    vectors.push(readsb(&["--devel=lastStatus,5", "--bogus"]));
    vectors.push(readsb(&["--devel=dump_reduce", "stray"]));
    run_vectors!("devel", harness, vectors)
}

/// String and path options with awkward values, `--db-file`, and `--dump-beast`.
fn string_option_vectors() -> Vec<Vec<String>> {
    let mut vectors = option_values(
        &[
            "--write-json",
            "--write-prom",
            "--write-globe-history",
            "--write-state",
            "--heatmap-dir",
            "--full-trace-dir",
            "--gain",
        ],
        &["/tmp/x", "", " spaced dir", "a,b", "\u{e9}", "-", "--lat"],
        3,
    );
    vectors.extend(option_values(
        &["--db-file"],
        &[
            "tar1090",
            "none",
            "",
            "TAR1090",
            "None",
            "x.csv.gz",
            "/usr/share/db.csv.gz",
            "tar1090 ",
        ],
        3,
    ));
    vectors.extend(option_values(
        &["--dump-beast"],
        &[
            "",
            "/d",
            "/d,",
            "/d,5",
            "/d,5,7",
            "/d,5,300",
            "/d,abc,xyz",
            ",5",
            ",,",
            "/d,5,6,7",
            "/d,-1,-129",
            "/d,2147483648,128",
            "/d,,",
            "a,b,c,d,e,f",
        ],
        3,
    ));
    vectors
}

/// Every switch alone, twice, with a value it does not take, and with a stray argument.
fn switch_vectors() -> Vec<Vec<String>> {
    let mut vectors = Vec::new();
    for switch in [
        "--raw",
        "--modeac",
        "--modeac-auto",
        "--forward-mlat",
        "--forward-mlat-sbs",
        "--mlat",
        "--onlyaddr",
        "--metric",
        "--gnss",
        "--stats",
        "--stats-range",
        "--quiet",
        "--dcfilter",
        "--enable-biastee",
        "--fix",
        "--no-fix",
        "--no-fix-df",
        "--aggressive",
        "--interactive",
        "--no-interactive",
        "--write-state-only-on-exit",
        "--write-json-globe-index",
        "--write-receiver-id-json",
        "--write-json-gzip",
        "--write-binCraft-old",
        "--db-file-lt",
    ] {
        vectors.push(readsb(&[switch]));
        vectors.push(readsb(&[switch, switch]));
        vectors.push(readsb(&[&format!("{switch}=1")]));
        // With --write-json-globe-index set, the reference crashes (SIGSEGV, status 139) in
        // `cleanup_and_exit` on any failure after the option, so no failing vector follows it.
        if switch != "--write-json-globe-index" {
            vectors.push(readsb(&[switch, "stray"]));
        }
    }
    vectors
}

/// Options interacting with each other, repeats, and arguments that fail part-way.
fn combination_vectors() -> Vec<Vec<String>> {
    let combinations: &[&[&str]] = &[
        &["--interactive", "--no-interactive"],
        &["--no-interactive", "--interactive"],
        &["--show-only=1", "--interactive"],
        &["--interactive", "--show-only=1"],
        &["--interactive", "--cpr-focus=1"],
        &["--interactive", "--trace-focus=1"],
        &["--interactive", "--leg-focus=1"],
        &["--quiet", "--no-interactive"],
        &["--fix", "--no-fix", "--aggressive"],
        &["--aggressive", "--fix"],
        &["--aggressive", "--no-fix"],
        &["--stats", "--stats-every=30"],
        &["--stats-every=30", "--stats"],
        &["--stats-every=4", "--stats"],
        &["--stats", "--stats-every=4"],
        &["--stats", "--stats-every", "abc"],
        &["--stats-every=abc", "--stats"],
        &["--lat=1", "--lat=2"],
        &["--lat", "1", "--lon", "2", "--lat", "3"],
        &["--heatmap=5", "--heatmap=abc"],
        &["--heatmap=5", "--heatmap=-5"],
        &["--heatmap=abc", "--heatmap=7"],
        &[
            "--write-state-every=100",
            "--write-state-every=1",
            "--lat=1",
        ],
        &["--lat=1", "--write-state-every=1", "--lat=2"],
        &["--write-state-every=100", "--write-state-every=200"],
        &["--ac-hash-bits=3", "--ac-hash-bits=30"],
        &["--show-only=1", "--show-only=2"],
        &["--show-only=1", "--bogus"],
        &["--process-only=1", "--leg-focus=2", "--bogus", "--lat=1"],
        &["--cpr-focus=1", "stray"],
        &["--receiver-focus=1", "--receiver-focus=2"],
        &["--debug=b", "--show-only=1"],
        &["--write-json=/a", "--write-json=/b", "--write-json="],
        &["--db-file=tar1090", "--db-file=none"],
        &["--db-file=none", "--db-file=x"],
        &["--dump-beast=/a,5,6", "--dump-beast=/b"],
        &["--dump-beast=/a,5,6", "--dump-beast=,"],
        &["--snip=5"],
        &["--snip", "abc"],
        &["--snip=-3"],
        &["--snip=5", "--bogus"],
        &["--lat=1", "--show-only=2", "--snip=5", "--filter-DF=1,2"],
        &["--filter-DF=1,2", "--snip=5"],
        &["--lat"],
        &["--raw=5"],
        &["--stat"],
        &["--no-"],
        &["--lat=1", "stray"],
        &["stray", "--lat=1", "stray2"],
        &["--"],
        &["--lat=1", "--", "--lon=2"],
        &["--json-reliable", "--lat", "1"],
        &["--gain=auto", "--gain=12.5"],
        &["--freq=1090000000", "--freq=1"],
    ];
    combinations
        .iter()
        .map(|combination| readsb(combination))
        .collect()
}

#[test]
fn differential_strings_switches_and_combinations() -> Result<(), String> {
    let harness = harness_or_skip!();
    let mut vectors = string_option_vectors();
    vectors.extend(switch_vectors());
    vectors.extend(combination_vectors());
    run_vectors!("strings, switches, and combinations", harness, vectors)
}

#[test]
fn differential_viewadsb_personality() -> Result<(), String> {
    let harness = harness_or_skip!();
    let mut vectors = Vec::new();
    for argv0 in ["viewadsb", "/usr/bin/oxide1090-viewadsb", "xviewadsby"] {
        for args in [
            &["--no-interactive"][..],
            &["--lat=1", "--lon=2"],
            &["--no-interactive", "--lat=5"],
            &["--interactive-ttl=5"],
            &["--modeac", "--fix", "--no-fix", "--metric"],
            &["--show-only=4840d6"],
            &["--show-only=4840d6", "--no-interactive"],
            &["--filter-DF=11,17"],
            &["--receiver-focus=0123456789abcdef"],
            &["--cpr-focus=1", "--quiet"],
            &["--debug=nPS"],
            &["--debug=z"],
            &["--max-range=100"],
            &["--stats"],
            &["--snip=5"],
            &["--raw"],
            &["--no-interactive", "--interactive"],
            &["--quiet", "--no-interactive", "--quiet"],
        ] {
            let mut vector = vec![argv0.to_owned()];
            vector.extend(args.iter().map(|arg| (*arg).to_owned()));
            vectors.push(vector);
        }
    }
    run_vectors!("viewadsb personality", harness, vectors)
}

#[test]
fn the_vector_lists_are_not_empty() {
    assert!(NUMBERS.len() > 50);
    assert!(HEX_VALUES.len() > 15);
    assert_eq!(
        option_values(&["--a", "--b"], &["1", "2", "3"], 1).len(),
        2 * 4
    );
}
