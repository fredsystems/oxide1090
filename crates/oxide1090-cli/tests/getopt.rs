// Copyright (C) 2026 Fred Clausen
// SPDX-License-Identifier: GPL-3.0-or-later

//! The getopt engine and `argp_parse` driver: unit-level behaviour, then the
//! same behaviour against the C reference.
//!
//! The differential half runs the reference with `Invocation::argv0` set to
//! `readsb` (or `viewadsb`) and compares what our parse prints with what the
//! reference prints before the `Error parsing ...` and `invoked by:` lines
//! that `parseCommandLine` adds (Subtask 02.10), and our permuted `argv` with
//! the `invoked by:` line. Every vector uses options that cannot fail in
//! readsb's real handlers, so a handler that always continues is equivalent.
//!
//! The differential tests are skipped, not failed, when
//! `OXIDE1090_READSB_REFERENCE` is unset. The skip is reported with
//! `eprintln!`: test code may print.

use std::ffi::OsString;
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering as AtomicOrdering};
use std::time::Duration;

use oxide1090_cli::{
    ArgpOutcome, BufferConsole, Getopt, GetoptEvent, HandlerResult, OptionKey, Ordering,
    Personality, READSB_OPTIONS, VERSION_STRING, argp_parse, render_help, render_usage,
};
use oxide1090_difftest::{Environment, Invocation, Reference, run};

const TIMEOUT: Duration = Duration::from_secs(10);

fn argv(args: &[&str]) -> Vec<Vec<u8>> {
    argv_with("readsb", args)
}

fn argv_with(argv0: &str, args: &[&str]) -> Vec<Vec<u8>> {
    std::iter::once(argv0)
        .chain(args.iter().copied())
        .map(|arg| arg.as_bytes().to_vec())
        .collect()
}

fn text(vectors: &[Vec<u8>]) -> Vec<String> {
    vectors
        .iter()
        .map(|vector| String::from_utf8_lossy(vector).into_owned())
        .collect()
}

fn lossy(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// The table index of the first row named `name` (the `val` the C
/// `long_opts` entry carries).
fn row_of(name: &str) -> usize {
    READSB_OPTIONS
        .iter()
        .position(|row| row.name == Some(name))
        .unwrap_or(usize::MAX)
}

fn event(name: &str, arg: Option<&str>) -> GetoptEvent {
    GetoptEvent::Option {
        row: row_of(name),
        arg: arg.map(|arg| arg.as_bytes().to_vec()),
    }
}

struct Scan {
    events: Vec<GetoptEvent>,
    err: String,
    getopt: Getopt,
}

impl Scan {
    fn argv(&self) -> Vec<String> {
        text(self.getopt.argv())
    }

    fn remaining(&self) -> Vec<String> {
        text(self.getopt.remaining())
    }
}

/// Calls `Getopt::next` until it returns `None` or an error, as `argp_parse`
/// does.
fn scan_with(ordering: Ordering, args: &[&str]) -> Scan {
    let mut getopt = Getopt::new(argv(args), ordering);
    let mut console = BufferConsole::default();
    let mut events = Vec::new();
    while let Some(next) = getopt.next(READSB_OPTIONS, &mut console) {
        let stop = next == GetoptEvent::Error;
        events.push(next);
        if stop {
            break;
        }
    }
    Scan {
        events,
        err: lossy(&console.err),
        getopt,
    }
}

fn scan(args: &[&str]) -> Scan {
    scan_with(Ordering::Permute, args)
}

struct Parsed {
    outcome: ArgpOutcome,
    console: BufferConsole,
    getopt: Getopt,
    keys: Vec<(OptionKey, Option<String>)>,
}

impl Parsed {
    fn argv(&self) -> Vec<String> {
        text(self.getopt.argv())
    }

    fn err(&self) -> String {
        lossy(&self.console.err)
    }
}

/// Runs `argp_parse` with a handler that continues for every option.
fn parse_full(argv: Vec<Vec<u8>>, ordering: Ordering) -> Parsed {
    let personality = Personality::from_argv0(argv.first().map_or(&[][..], Vec::as_slice));
    let mut getopt = Getopt::new(argv, ordering);
    let mut console = BufferConsole::default();
    let mut keys = Vec::new();
    let outcome = argp_parse(&mut getopt, personality, &mut console, |key, arg, _, _| {
        keys.push((key, arg.map(lossy)));
        HandlerResult::Continue
    });
    Parsed {
        outcome,
        console,
        getopt,
        keys,
    }
}

fn parse(args: &[&str]) -> Parsed {
    parse_full(argv(args), Ordering::Permute)
}

const fn try_line() -> &'static str {
    "Try `readsb --help' or `readsb --usage' for more information.\n"
}

// ---------------------------------------------------------------------
// Permutation
// ---------------------------------------------------------------------

#[test]
fn permutation_vectors_match_the_reference_table() {
    let vectors: &[(&[&str], &str)] = &[
        (
            &["a", "b", "--quiet", "c", "--bogus", "d"],
            "--quiet a b c --bogus d",
        ),
        (
            &["a", "--quiet", "b", "--lat", "5", "c", "d", "--bogus"],
            "--quiet --lat 5 a b c d --bogus",
        ),
        (&["a", "b", "c", "--quiet"], "--quiet a b c"),
        (&["a", "--quiet", "--bogus"], "--quiet a --bogus"),
        (&["a", "b", "--", "--quiet", "c"], "-- a b --quiet c"),
        (
            &["a", "--quiet", "b", "--", "c", "--lat"],
            "--quiet -- a b c --lat",
        ),
        (
            &["a", "b", "--lat", "5", "--quiet", "--quiet", "c"],
            "--lat 5 --quiet --quiet a b c",
        ),
        (&["a", "--lat"], "a --lat"),
        (
            &["--device-type=none", "foo", "--quiet"],
            "--device-type=none --quiet foo",
        ),
    ];
    for (args, permuted) in vectors {
        let parsed = parse(args);
        assert_eq!(
            parsed.outcome,
            ArgpOutcome::Failed,
            "{args:?} must fail (error or positional)"
        );
        assert_eq!(
            parsed.argv().join(" "),
            format!("readsb {permuted}"),
            "{args:?}"
        );
    }
}

#[test]
fn permutation_returns_the_positionals_after_the_options() {
    let scan = scan(&["a", "b", "--quiet", "c"]);
    assert_eq!(scan.events, vec![event("quiet", None)]);
    assert_eq!(scan.argv(), ["readsb", "--quiet", "a", "b", "c"]);
    assert_eq!(scan.remaining(), ["a", "b", "c"]);
    assert_eq!(scan.getopt.optind(), 2);
}

#[test]
fn permutation_exchanges_blocks_of_different_lengths() {
    // Three skipped non-options swapped with a two-element option block, and
    // a one-element block swapped with a four-element block.
    let scan = scan(&["a", "b", "c", "--lat", "5", "d"]);
    assert_eq!(scan.argv(), ["readsb", "--lat", "5", "a", "b", "c", "d"]);
    assert_eq!(scan.remaining(), ["a", "b", "c", "d"]);

    let scan = self::scan(&["a", "--lat", "5", "--lon", "6", "b"]);
    assert_eq!(
        scan.argv(),
        ["readsb", "--lat", "5", "--lon", "6", "a", "b"]
    );
}

#[test]
fn a_failing_option_is_not_moved() {
    let scan = scan(&["a", "--quiet", "--bogus"]);
    assert_eq!(scan.argv(), ["readsb", "--quiet", "a", "--bogus"]);
    assert_eq!(scan.events, vec![event("quiet", None), GetoptEvent::Error]);
}

#[test]
fn double_dash_moves_to_the_front_of_the_non_options() {
    let scan = scan(&["a", "b", "--", "--quiet", "c"]);
    assert_eq!(scan.events.len(), 0);
    assert_eq!(scan.argv(), ["readsb", "--", "a", "b", "--quiet", "c"]);
    assert_eq!(scan.remaining(), ["a", "b", "--quiet", "c"]);

    let scan = self::scan(&["--", "--quiet"]);
    assert_eq!(scan.events.len(), 0);
    assert_eq!(scan.argv(), ["readsb", "--", "--quiet"]);
    assert_eq!(scan.remaining(), ["--quiet"]);
}

#[test]
fn a_lone_double_dash_leaves_no_positionals() {
    let scan = scan(&["--"]);
    assert_eq!(scan.events.len(), 0);
    assert_eq!(scan.argv(), ["readsb", "--"]);
    assert_eq!(scan.remaining().len(), 0);
    assert_eq!(scan.getopt.optind(), 2);

    let parsed = parse(&["--"]);
    assert_eq!(parsed.outcome, ArgpOutcome::Parsed);
}

#[test]
fn require_order_stops_at_the_first_non_option() {
    let scan = scan_with(Ordering::RequireOrder, &["--quiet", "foo", "--bogus"]);
    assert_eq!(scan.events, vec![event("quiet", None)]);
    assert_eq!(scan.err.len(), 0);
    assert_eq!(scan.argv(), ["readsb", "--quiet", "foo", "--bogus"]);
    assert_eq!(scan.remaining(), ["foo", "--bogus"]);

    let parsed = parse_full(argv(&["--quiet", "foo", "--bogus"]), Ordering::RequireOrder);
    assert_eq!(parsed.outcome, ArgpOutcome::Failed);
    assert_eq!(parsed.err(), "");
}

#[test]
fn require_order_still_honours_double_dash() {
    let scan = scan_with(Ordering::RequireOrder, &["--quiet", "--", "--lat", "x"]);
    assert_eq!(scan.events, vec![event("quiet", None)]);
    assert_eq!(scan.remaining(), ["--lat", "x"]);
    assert_eq!(scan.argv(), ["readsb", "--quiet", "--", "--lat", "x"]);
}

#[test]
fn require_order_does_not_permute() {
    let scan = scan_with(Ordering::RequireOrder, &["a", "--quiet"]);
    assert_eq!(scan.events.len(), 0);
    assert_eq!(scan.argv(), ["readsb", "a", "--quiet"]);
    assert_eq!(scan.remaining(), ["a", "--quiet"]);
}

// ---------------------------------------------------------------------
// Matching and arguments
// ---------------------------------------------------------------------

#[test]
fn an_unambiguous_prefix_selects_its_option() {
    assert_eq!(scan(&["--quie"]).events, vec![event("quiet", None)]);
    assert_eq!(scan(&["--la=5"]).events, vec![event("lat", Some("5"))]);
    assert_eq!(
        scan(&["--device", "none"]).events,
        vec![event("device-type", Some("none"))]
    );
}

#[test]
fn an_exact_name_beats_longer_names_it_prefixes() {
    assert_eq!(scan(&["--stats"]).events, vec![event("stats", None)]);
    assert_eq!(scan(&["--net"]).events, vec![event("net", None)]);
    assert_eq!(scan(&["--no-fix"]).events, vec![event("no-fix", None)]);
    assert_eq!(scan(&["--fix"]).events, vec![event("fix", None)]);
}

#[test]
fn the_duplicate_beast_serial_rows_resolve_to_the_first_when_exact() {
    let rows: Vec<usize> = READSB_OPTIONS
        .iter()
        .enumerate()
        .filter(|(_, row)| row.name == Some("beast-serial"))
        .map(|(index, _)| index)
        .collect();
    assert_eq!(rows.len(), 2);
    let scan = scan(&["--beast-serial=/dev/x"]);
    assert_eq!(
        scan.events,
        vec![GetoptEvent::Option {
            row: rows[0],
            arg: Some(b"/dev/x".to_vec())
        }]
    );
}

#[test]
fn hidden_rows_are_accepted() {
    for name in ["aggressive", "mlat", "dcfilter", "enable-biastee"] {
        let flag = format!("--{name}");
        assert_eq!(scan(&[&flag]).events, vec![event(name, None)], "{name}");
    }
}

#[test]
fn a_prefix_shared_by_several_options_is_ambiguous() {
    let scan = scan(&["--stat"]);
    assert_eq!(scan.events, vec![GetoptEvent::Error]);
    assert_eq!(
        scan.err,
        "readsb: option '--stat' is ambiguous; possibilities: '--stats' '--stats-range' '--stats-every'\n"
    );
}

#[test]
fn ambiguity_names_the_typed_text_including_a_value() {
    assert_eq!(
        scan(&["--he"]).err,
        "readsb: option '--he' is ambiguous; possibilities: '--heatmap-dir' '--heatmap'\n"
    );
    assert_eq!(
        scan(&["--he=5"]).err,
        "readsb: option '--he=5' is ambiguous; possibilities: '--heatmap-dir' '--heatmap'\n"
    );
}

#[test]
fn ambiguity_lists_duplicate_rows_once_per_row() {
    assert_eq!(
        scan(&["--beast-seri"]).err,
        "readsb: option '--beast-seri' is ambiguous; possibilities: '--beast-serial' '--beast-serial'\n"
    );
}

#[test]
fn ambiguity_lists_every_matching_name_in_table_order() {
    let names: Vec<&str> = READSB_OPTIONS
        .iter()
        .filter_map(|row| row.name)
        .filter(|name| name.starts_with("net-"))
        .collect();
    assert_eq!(names.len(), 43);
    let mut expected = String::from("readsb: option '--net-' is ambiguous; possibilities:");
    for name in &names {
        expected.push_str(" '--");
        expected.push_str(name);
        expected.push('\'');
    }
    expected.push('\n');
    assert_eq!(scan(&["--net-"]).err, expected);
}

#[test]
fn matching_is_case_sensitive() {
    let scan = scan(&["--filter-df=1"]);
    assert_eq!(scan.events, vec![GetoptEvent::Error]);
    assert_eq!(scan.err, "readsb: unrecognized option '--filter-df=1'\n");
    assert_eq!(
        self::scan(&["--filter-DF=1"]).events,
        vec![event("filter-DF", Some("1"))]
    );
}

#[test]
fn an_empty_name_matches_every_option_so_is_ambiguous() {
    let scan = scan(&["--=x"]);
    assert_eq!(scan.events, vec![GetoptEvent::Error]);
    assert!(
        scan.err
            .starts_with("readsb: option '--=x' is ambiguous; possibilities: '--"),
        "{}",
        scan.err
    );
    let named = READSB_OPTIONS
        .iter()
        .filter(|row| row.name.is_some())
        .count();
    // One quoted name for the typed text, then one per candidate.
    assert_eq!(scan.err.matches(" '--").count(), named + 1);
}

#[test]
fn an_equals_argument_may_be_empty() {
    assert_eq!(scan(&["--lat="]).events, vec![event("lat", Some(""))]);
}

#[test]
fn an_equals_argument_keeps_later_equals_signs() {
    assert_eq!(
        scan(&["--net-connector=a=b,c"]).events,
        vec![event("net-connector", Some("a=b,c"))]
    );
}

#[test]
fn a_required_argument_takes_the_next_element_unconditionally() {
    let scan = scan(&["--lat", "--", "--lon", "5"]);
    assert_eq!(
        scan.events,
        vec![event("lat", Some("--")), event("lon", Some("5"))]
    );
    assert_eq!(scan.remaining().len(), 0);

    assert_eq!(
        self::scan(&["--lat", "--quiet"]).events,
        vec![event("lat", Some("--quiet"))]
    );
    assert_eq!(
        self::scan(&["--lat", ""]).events,
        vec![event("lat", Some(""))]
    );
}

#[test]
fn a_no_argument_option_does_not_consume_the_next_element() {
    let scan = scan(&["--quiet", "5"]);
    assert_eq!(scan.events, vec![event("quiet", None)]);
    assert_eq!(scan.remaining(), ["5"]);
}

#[test]
fn argument_bytes_need_not_be_utf8() {
    let mut getopt = Getopt::new(
        vec![b"readsb".to_vec(), b"--lat".to_vec(), vec![0xff, 0xfe]],
        Ordering::Permute,
    );
    let mut console = BufferConsole::default();
    assert_eq!(
        getopt.next(READSB_OPTIONS, &mut console),
        Some(GetoptEvent::Option {
            row: row_of("lat"),
            arg: Some(vec![0xff, 0xfe])
        })
    );
}

// ---------------------------------------------------------------------
// Diagnostics
// ---------------------------------------------------------------------

#[test]
fn unrecognized_option_names_the_typed_text() {
    let scan = scan(&["--bogus"]);
    assert_eq!(scan.events, vec![GetoptEvent::Error]);
    assert_eq!(scan.err, "readsb: unrecognized option '--bogus'\n");
    assert_eq!(
        self::scan(&["--bogus=1"]).err,
        "readsb: unrecognized option '--bogus=1'\n"
    );
    assert_eq!(
        self::scan(&["--help=1"]).err,
        "readsb: unrecognized option '--help=1'\n"
    );
    assert_eq!(
        self::scan(&["----"]).err,
        "readsb: unrecognized option '----'\n"
    );
}

#[test]
fn help_is_not_an_option_for_getopt() {
    for args in [&["extra", "--help"][..], &["--quiet", "--help"][..]] {
        let scan = scan(args);
        assert_eq!(
            scan.err, "readsb: unrecognized option '--help'\n",
            "{args:?}"
        );
    }
}

#[test]
fn missing_argument_names_the_full_option_not_the_typed_prefix() {
    let scan = scan(&["--lat"]);
    assert_eq!(scan.events, vec![GetoptEvent::Error]);
    assert_eq!(scan.err, "readsb: option '--lat' requires an argument\n");
    assert_eq!(
        self::scan(&["--lo"]).err,
        "readsb: option '--lon' requires an argument\n"
    );
    assert_eq!(
        self::scan(&["--device-type"]).err,
        "readsb: option '--device-type' requires an argument\n"
    );
}

#[test]
fn unexpected_argument_names_the_full_option() {
    assert_eq!(
        scan(&["--quiet=x"]).err,
        "readsb: option '--quiet' doesn't allow an argument\n"
    );
    assert_eq!(
        scan(&["--qui=x"]).err,
        "readsb: option '--quiet' doesn't allow an argument\n"
    );
    assert_eq!(
        scan(&["--quiet="]).err,
        "readsb: option '--quiet' doesn't allow an argument\n"
    );
}

#[test]
fn single_dash_reports_the_first_character() {
    for (arg, expected) in [
        ("-x", "x"),
        ("-l", "l"),
        ("-abc", "a"),
        ("-V", "V"),
        ("-?", "?"),
        ("-=", "="),
    ] {
        let scan = scan(&[arg]);
        assert_eq!(scan.events, vec![GetoptEvent::Error], "{arg}");
        assert_eq!(
            scan.err,
            format!("readsb: invalid option -- '{expected}'\n"),
            "{arg}"
        );
    }
    assert_eq!(
        scan(&["--quiet", "-V"]).err,
        "readsb: invalid option -- 'V'\n"
    );
}

#[test]
fn a_short_cluster_is_reported_one_character_per_call() {
    let mut getopt = Getopt::new(argv(&["-abc", "--quiet"]), Ordering::Permute);
    let mut console = BufferConsole::default();
    for _ in 0..3 {
        assert_eq!(
            getopt.next(READSB_OPTIONS, &mut console),
            Some(GetoptEvent::Error)
        );
    }
    assert_eq!(
        lossy(&console.err),
        "readsb: invalid option -- 'a'\nreadsb: invalid option -- 'b'\nreadsb: invalid option -- 'c'\n"
    );
    assert_eq!(
        getopt.next(READSB_OPTIONS, &mut console),
        Some(GetoptEvent::Option {
            row: row_of("quiet"),
            arg: None
        })
    );
    assert_eq!(getopt.next(READSB_OPTIONS, &mut console), None);
}

#[test]
fn a_non_ascii_short_option_reports_its_first_byte() {
    let mut getopt = Getopt::new(
        vec![b"readsb".to_vec(), vec![b'-', 0xc3, 0xa9]],
        Ordering::Permute,
    );
    let mut console = BufferConsole::default();
    assert_eq!(
        getopt.next(READSB_OPTIONS, &mut console),
        Some(GetoptEvent::Error)
    );
    assert_eq!(console.err, b"readsb: invalid option -- '\xc3'\n");
}

#[test]
fn a_single_dash_is_a_non_option() {
    let scan = scan(&["-"]);
    assert_eq!(scan.events.len(), 0);
    assert_eq!(scan.err.len(), 0);
    assert_eq!(scan.remaining(), ["-"]);
}

#[test]
fn diagnostics_are_prefixed_with_the_raw_argv0() {
    let mut getopt = Getopt::new(
        argv_with("/nix/store/x/bin/readsb", &["--bogus"]),
        Ordering::Permute,
    );
    let mut console = BufferConsole::default();
    getopt.next(READSB_OPTIONS, &mut console);
    assert_eq!(
        lossy(&console.err),
        "/nix/store/x/bin/readsb: unrecognized option '--bogus'\n"
    );

    let mut getopt = Getopt::new(argv_with("", &["--bogus"]), Ordering::Permute);
    let mut console = BufferConsole::default();
    getopt.next(READSB_OPTIONS, &mut console);
    assert_eq!(lossy(&console.err), ": unrecognized option '--bogus'\n");
}

#[test]
fn an_empty_argv_scans_nothing() {
    let mut getopt = Getopt::new(Vec::new(), Ordering::Permute);
    let mut console = BufferConsole::default();
    assert_eq!(getopt.next(READSB_OPTIONS, &mut console), None);
    assert_eq!(getopt.remaining().len(), 0);
    assert_eq!(getopt.argv0(), b"");
}

#[test]
fn an_argv_of_only_the_program_name_scans_nothing() {
    let scan = scan(&[]);
    assert_eq!(scan.events.len(), 0);
    assert_eq!(scan.remaining().len(), 0);
}

#[test]
fn only_the_first_error_is_seen_through_argp_parse() {
    let parsed = parse(&["--bogus", "--worse", "-x"]);
    assert_eq!(parsed.outcome, ArgpOutcome::Failed);
    assert_eq!(
        parsed.err(),
        format!("readsb: unrecognized option '--bogus'\n{}", try_line())
    );
}

// ---------------------------------------------------------------------
// last_arg_index / argv_mut
// ---------------------------------------------------------------------

#[test]
fn last_arg_index_names_the_element_holding_the_argument() {
    let mut getopt = Getopt::new(
        argv(&["--lat=5", "--lon", "6", "--quiet"]),
        Ordering::Permute,
    );
    let mut console = BufferConsole::default();

    assert!(getopt.next(READSB_OPTIONS, &mut console).is_some());
    assert_eq!(getopt.last_arg_index(), Some(1));
    assert!(getopt.next(READSB_OPTIONS, &mut console).is_some());
    assert_eq!(getopt.last_arg_index(), Some(3));
    assert!(getopt.next(READSB_OPTIONS, &mut console).is_some());
    assert_eq!(getopt.last_arg_index(), None);
    assert_eq!(getopt.next(READSB_OPTIONS, &mut console), None);
    assert_eq!(getopt.last_arg_index(), None);
}

#[test]
fn argv_mut_edits_are_visible_in_the_permuted_argv() {
    let mut getopt = Getopt::new(argv(&["a", "--filter-DF=17,18", "b"]), Ordering::Permute);
    let mut console = BufferConsole::default();
    assert!(getopt.next(READSB_OPTIONS, &mut console).is_some());
    let index = getopt.last_arg_index().unwrap();
    assert_eq!(index, 2);
    getopt.argv_mut()[index] = b"--filter-DF=17".to_vec();
    assert_eq!(getopt.next(READSB_OPTIONS, &mut console), None);
    assert_eq!(text(getopt.argv()), ["readsb", "--filter-DF=17", "a", "b"]);
}

// ---------------------------------------------------------------------
// argp_parse
// ---------------------------------------------------------------------

#[test]
fn argp_parse_hands_the_handler_each_key_and_argument_in_order() {
    let parsed = parse(&[
        "--lat",
        "5",
        "--quiet",
        "--net-connector=1.2.3.4,1,beast_in",
    ]);
    assert_eq!(parsed.outcome, ArgpOutcome::Parsed);
    assert_eq!(
        parsed.keys,
        vec![
            (OptionKey::Lat, Some("5".to_string())),
            (OptionKey::Quiet, None),
            (
                OptionKey::NetConnector,
                Some("1.2.3.4,1,beast_in".to_string())
            ),
        ]
    );
    assert_eq!(parsed.console.err.len(), 0);
    assert_eq!(parsed.console.out.len(), 0);
}

#[test]
fn argp_parse_with_no_arguments_parses() {
    let parsed = parse(&[]);
    assert_eq!(parsed.outcome, ArgpOutcome::Parsed);
    assert_eq!(parsed.keys.len(), 0);
}

#[test]
fn argp_parse_prints_the_try_line_after_a_getopt_error() {
    let parsed = parse(&["--bogus"]);
    assert_eq!(parsed.outcome, ArgpOutcome::Failed);
    assert_eq!(
        parsed.err(),
        format!("readsb: unrecognized option '--bogus'\n{}", try_line())
    );

    let parsed = parse_full(argv_with("/usr/bin/readsb", &["-x"]), Ordering::Permute);
    assert_eq!(
        parsed.err(),
        "/usr/bin/readsb: invalid option -- 'x'\n\
         Try `/usr/bin/readsb --help' or `/usr/bin/readsb --usage' for more information.\n"
    );
}

#[test]
fn argp_parse_fails_silently_on_a_positional() {
    for args in [
        &["foo"][..],
        &["-"][..],
        &["--", "--quiet"][..],
        &["--quiet", "x"][..],
    ] {
        let parsed = parse(args);
        assert_eq!(parsed.outcome, ArgpOutcome::Failed, "{args:?}");
        assert_eq!(parsed.err(), "", "{args:?}");
    }
}

#[test]
fn argp_parse_runs_the_handler_for_options_before_a_positional() {
    let parsed = parse(&["--quiet", "foo"]);
    assert_eq!(parsed.keys, vec![(OptionKey::Quiet, None)]);
}

#[test]
fn argp_parse_stops_at_a_handler_that_returns_unknown() {
    let mut getopt = Getopt::new(argv(&["--quiet", "--fix", "--net"]), Ordering::Permute);
    let mut console = BufferConsole::default();
    let mut seen = Vec::new();
    let outcome = argp_parse(
        &mut getopt,
        Personality::Readsb,
        &mut console,
        |key, _, _, _| {
            seen.push(key);
            if key == OptionKey::Fix {
                HandlerResult::Unknown
            } else {
                HandlerResult::Continue
            }
        },
    );
    assert_eq!(outcome, ArgpOutcome::Failed);
    assert_eq!(seen, vec![OptionKey::Quiet, OptionKey::Fix]);
    assert_eq!(console.err.len(), 0);
}

#[test]
fn argp_parse_relays_exit_and_snip_from_the_handler() {
    let mut getopt = Getopt::new(argv(&["--quiet", "--fix"]), Ordering::Permute);
    let mut console = BufferConsole::default();
    let outcome = argp_parse(
        &mut getopt,
        Personality::Readsb,
        &mut console,
        |key, _, _, _| {
            if key == OptionKey::Quiet {
                HandlerResult::Exit(3)
            } else {
                HandlerResult::Continue
            }
        },
    );
    assert_eq!(outcome, ArgpOutcome::Exit(3));

    let mut getopt = Getopt::new(argv(&["--quiet"]), Ordering::Permute);
    let outcome = argp_parse(
        &mut getopt,
        Personality::Readsb,
        &mut console,
        |_, _, _, _| HandlerResult::Snip(-7),
    );
    assert_eq!(outcome, ArgpOutcome::Snip(-7));
}

#[test]
fn argp_parse_lets_the_handler_edit_its_own_argument() {
    let mut getopt = Getopt::new(argv(&["--filter-DF=17,18"]), Ordering::Permute);
    let mut console = BufferConsole::default();
    let outcome = argp_parse(
        &mut getopt,
        Personality::Readsb,
        &mut console,
        |key, arg, getopt, _| {
            assert_eq!(key, OptionKey::FilterDF);
            assert_eq!(arg, Some(&b"17,18"[..]));
            if let Some(index) = getopt.last_arg_index() {
                getopt.argv_mut()[index] = b"--filter-DF=17".to_vec();
            }
            HandlerResult::Continue
        },
    );
    assert_eq!(outcome, ArgpOutcome::Parsed);
    assert_eq!(text(getopt.argv()), ["readsb", "--filter-DF=17"]);
}

#[test]
fn argp_parse_uses_the_personality_table() {
    let parsed = parse_full(argv_with("viewadsb", &["--he"]), Ordering::Permute);
    assert_eq!(parsed.outcome, ArgpOutcome::Failed);
    assert_eq!(
        parsed.err(),
        "viewadsb: unrecognized option '--he'\n\
         Try `viewadsb --help' or `viewadsb --usage' for more information.\n"
    );
    let parsed = parse_full(argv_with("viewadsb", &["--lat=5"]), Ordering::Permute);
    assert_eq!(parsed.outcome, ArgpOutcome::Parsed);
}

#[test]
fn argv1_special_cases_print_and_exit() {
    let help = render_help(Personality::Readsb, b"readsb");
    let usage = render_usage(Personality::Readsb, b"readsb");
    let version = format!("{VERSION_STRING}\n");

    for (args, status, out, err) in [
        (&["--help"][..], 0, &help[..], ""),
        (&["-?"][..], 0, &help[..], ""),
        (&["--usage"][..], 0, &usage[..], ""),
        (&["--version"][..], 0, &b""[..], version.as_str()),
        (&["-V"][..], 0, &b""[..], version.as_str()),
        (&["--help", "extra"][..], 1, &help[..], ""),
        (&["-?", "x"][..], 1, &help[..], ""),
        (&["--usage", "x"][..], 1, &usage[..], ""),
        (&["--version", "foo"][..], 1, &b""[..], version.as_str()),
        (&["-V", "x"][..], 1, &b""[..], version.as_str()),
    ] {
        let parsed = parse(args);
        assert_eq!(parsed.outcome, ArgpOutcome::Exit(status), "{args:?}");
        assert_eq!(parsed.console.out, out, "{args:?}");
        assert_eq!(parsed.err(), err, "{args:?}");
        assert!(parsed.keys.is_empty(), "{args:?}");
    }
}

#[test]
fn argv1_special_cases_use_the_basename_and_personality_of_argv0() {
    let parsed = parse_full(
        argv_with("/usr/bin/oxide1090-viewadsb", &["--usage"]),
        Ordering::Permute,
    );
    assert_eq!(
        parsed.console.out,
        render_usage(Personality::Viewadsb, b"oxide1090-viewadsb")
    );
    assert_eq!(parsed.outcome, ArgpOutcome::Exit(0));
}

#[test]
fn argv1_special_cases_apply_only_to_an_exact_argv1() {
    let parsed = parse(&["--quiet", "--help"]);
    assert_eq!(parsed.outcome, ArgpOutcome::Failed);
    assert_eq!(
        parsed.err(),
        format!("readsb: unrecognized option '--help'\n{}", try_line())
    );

    let parsed = parse(&["--help=1"]);
    assert_eq!(parsed.outcome, ArgpOutcome::Failed);
    assert_eq!(
        parsed.err(),
        format!("readsb: unrecognized option '--help=1'\n{}", try_line())
    );

    let parsed = parse(&["extra", "--help"]);
    assert_eq!(parsed.outcome, ArgpOutcome::Failed);
    assert_eq!(parsed.console.out.len(), 0);

    let parsed = parse(&["--us"]);
    assert_eq!(parsed.outcome, ArgpOutcome::Failed);
    let parsed = parse(&["-Vx"]);
    assert_eq!(parsed.outcome, ArgpOutcome::Failed);
    assert_eq!(
        parsed.err(),
        format!("readsb: invalid option -- 'V'\n{}", try_line())
    );
}

// ---------------------------------------------------------------------
// Differential tests against the C reference
// ---------------------------------------------------------------------

fn scratch_dir() -> Result<PathBuf, String> {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let id = COUNTER.fetch_add(1, AtomicOrdering::Relaxed);
    let dir =
        std::env::temp_dir().join(format!("oxide1090-cli-getopt-{}-{id}", std::process::id()));
    fs::create_dir_all(&dir).map_err(|err| format!("creating {}: {err}", dir.display()))?;
    Ok(dir)
}

fn run_reference(
    reference: &Reference,
    argv0: &str,
    args: &[&str],
    ordering: Ordering,
) -> Result<oxide1090_difftest::Capture, String> {
    let workdir = scratch_dir()?;
    let mut invocation =
        Invocation::new(args.iter().map(OsString::from).collect(), workdir.clone());
    invocation.timeout = TIMEOUT;
    invocation.argv0 = Some(OsString::from(argv0));
    if ordering == Ordering::RequireOrder {
        let mut pairs = vec![
            (OsString::from("LC_ALL"), OsString::from("C")),
            (OsString::from("TZ"), OsString::from("UTC")),
            (OsString::from("POSIXLY_CORRECT"), OsString::from("1")),
        ];
        if let Some(path) = std::env::var_os("PATH") {
            pairs.push((OsString::from("PATH"), path));
        }
        invocation.env = Environment::Exact(pairs);
    }
    let capture = run(reference.path(), &invocation)
        .map_err(|err| format!("running the reference with {args:?}: {err}"))?;
    drop(fs::remove_dir_all(&workdir));
    Ok(capture)
}

/// `stderr` without its last two lines (`Error parsing ...` and
/// `invoked by: ...`), and the content of the last.
fn split_failure_tail(stderr: &[u8]) -> Result<(Vec<u8>, String), String> {
    let lines: Vec<&[u8]> = stderr.split_inclusive(|&byte| byte == b'\n').collect();
    let [head @ .., error_line, invoked_line] = lines.as_slice() else {
        return Err(format!("fewer than two stderr lines: {}", lossy(stderr)));
    };
    if !error_line.starts_with(b"Error parsing the given command line parameters") {
        return Err(format!(
            "second-to-last line is not the Error parsing line: {}",
            lossy(error_line)
        ));
    }
    let invoked = invoked_line
        .strip_prefix(b"invoked by: ")
        .and_then(|rest| rest.strip_suffix(b"\n"))
        .ok_or_else(|| format!("last line is not `invoked by:`: {}", lossy(invoked_line)))?;
    Ok((head.concat(), lossy(invoked)))
}

/// Runs `args` under the reference and under our parse, and describes the
/// first disagreement. `Ok(None)` when they agree.
fn compare_failure(
    reference: &Reference,
    argv0: &str,
    args: &[&str],
    ordering: Ordering,
) -> Result<Option<String>, String> {
    let capture = run_reference(reference, argv0, args, ordering)?;
    if capture.exit_status.code() != Some(1) {
        return Ok(Some(format!(
            "{argv0} {args:?}: the reference exited {:?}, not 1 (not a failing vector)",
            capture.exit_status
        )));
    }
    let (reference_err, reference_invoked) =
        split_failure_tail(&capture.stderr).map_err(|err| format!("{argv0} {args:?}: {err}"))?;

    let parsed = parse_full(argv_with(argv0, args), ordering);
    if parsed.outcome != ArgpOutcome::Failed {
        return Ok(Some(format!(
            "{argv0} {args:?}: our outcome is {:?}, not Failed",
            parsed.outcome
        )));
    }
    if parsed.console.err != reference_err {
        return Ok(Some(format!(
            "{argv0} {args:?}: stderr differs\n  reference: {:?}\n  rust:      {:?}",
            lossy(&reference_err),
            parsed.err()
        )));
    }
    let ours = parsed.argv().join(" ");
    if ours != reference_invoked {
        return Ok(Some(format!(
            "{argv0} {args:?}: permuted argv differs\n  reference: {reference_invoked:?}\n  rust:      {ours:?}"
        )));
    }
    if !capture.stdout.is_empty() || !parsed.console.out.is_empty() {
        return Ok(Some(format!("{argv0} {args:?}: unexpected stdout")));
    }
    Ok(None)
}

fn run_vectors(
    reference: &Reference,
    argv0: &str,
    vectors: &[&[&str]],
    ordering: Ordering,
) -> Result<(), String> {
    let mut failures = Vec::new();
    for args in vectors {
        if let Some(message) = compare_failure(reference, argv0, args, ordering)? {
            failures.push(message);
        }
    }
    if failures.is_empty() {
        Ok(())
    } else {
        Err(failures.join("\n"))
    }
}

macro_rules! reference_or_skip {
    () => {
        match Reference::from_env() {
            Ok(reference) => reference,
            Err(err) => {
                eprintln!(
                    "skipping: OXIDE1090_READSB_REFERENCE is not usable ({err}); \
                     enter the Nix dev shell (`direnv allow` / `nix develop`) to run this test"
                );
                return Ok(());
            }
        }
    };
}

#[test]
fn getopt_diagnostics_match_the_reference() -> Result<(), String> {
    let reference = reference_or_skip!();
    let vectors: &[&[&str]] = &[
        &["--bogus"],
        &["--bogus=1"],
        &["--Quiet"],
        &["--filter-df=1"],
        &["----"],
        &["--=x"],
        &["-x"],
        &["-l"],
        &["-abc"],
        &["-?x"],
        &["--quiet", "-V"],
        &["--he"],
        &["--he=5"],
        &["--stat"],
        &["--beast-seri"],
        &["--net-"],
        &["--n"],
        &["--lat"],
        &["--lo"],
        &["--device-type"],
        &["--quiet", "--lat"],
        &["--quiet=x"],
        &["--qui=x"],
        &["--quiet="],
        &["extra", "--help"],
        &["--quiet", "--help"],
        &["--help=1"],
        &["--us"],
        &["--lat=", "--bogus"],
        &["--lat", "--", "--bogus"],
        &["--lat", "--quiet", "--bogus"],
        &[
            "--la=5", "--quie", "--stats", "--net", "--fix", "--no-fix", "--bogus",
        ],
    ];
    run_vectors(&reference, "readsb", vectors, Ordering::Permute)
}

#[test]
fn positional_failures_and_permutation_match_the_reference() -> Result<(), String> {
    let reference = reference_or_skip!();
    let vectors: &[&[&str]] = &[
        &["foo"],
        &["-"],
        &["--", "--quiet"],
        &["--", "--bogus"],
        &["--quiet", "foo"],
        &["a", "b", "--quiet", "c", "--bogus", "d"],
        &["a", "--quiet", "b", "--lat", "5", "c", "d", "--bogus"],
        &["a", "b", "c", "--quiet"],
        &["a", "--quiet", "--bogus"],
        &["a", "b", "--", "--quiet", "c"],
        &["a", "--quiet", "b", "--", "c", "--lat"],
        &["a", "b", "--lat", "5", "--quiet", "--quiet", "c"],
        &["a", "--lat"],
        &["--device-type=none", "foo", "--quiet"],
        &["a", "b", "c", "--lat", "5", "d"],
        &["a", "--lat", "5", "--lon", "6", "b"],
        &["a", "b", "c", "d", "--quiet", "--fix"],
        &["a", "--quiet", "b", "--fix", "c", "--net", "d", "--no-fix"],
        &["--quiet", "a", "--", "b"],
        &["--lat", "--", "--lon", "5", "x"],
        &["a", "-x"],
        &["a", "--he"],
        &["a", "b", "--lat"],
    ];
    run_vectors(&reference, "readsb", vectors, Ordering::Permute)
}

#[test]
fn posixly_correct_matches_the_reference() -> Result<(), String> {
    let reference = reference_or_skip!();
    let vectors: &[&[&str]] = &[
        &["--quiet", "foo", "--bogus"],
        &["foo", "--quiet"],
        &["--quiet", "--fix", "foo", "--lat", "5"],
        &["--quiet", "--", "--bogus"],
        &["--quiet", "-", "--bogus"],
        &["--quiet", "--bogus", "foo"],
    ];
    run_vectors(&reference, "readsb", vectors, Ordering::RequireOrder)
}

#[test]
fn the_viewadsb_personality_matches_the_reference() -> Result<(), String> {
    let reference = reference_or_skip!();
    let vectors: &[&[&str]] = &[
        &["--bogus"],
        &["--he"],
        &["--lat"],
        &["--net-"],
        &["foo"],
        &["a", "--quiet", "b", "--lat", "5", "c"],
        &["--lat=5", "--bogus"],
    ];
    run_vectors(&reference, "viewadsb", vectors, Ordering::Permute)?;
    run_vectors(
        &reference,
        "/usr/bin/oxide1090-viewadsb",
        vectors,
        Ordering::Permute,
    )
}

#[test]
fn argv0_is_echoed_raw_like_the_reference() -> Result<(), String> {
    let reference = reference_or_skip!();
    let vectors: &[&[&str]] = &[&["--bogus"], &["-x"], &["foo", "--quiet"]];
    for argv0 in ["/usr/bin/readsb", "./readsb", "a/b/", "", "oxide1090"] {
        run_vectors(&reference, argv0, vectors, Ordering::Permute)?;
    }
    Ok(())
}

#[test]
fn argv1_special_cases_match_the_reference() -> Result<(), String> {
    let reference = reference_or_skip!();
    let mut failures = Vec::new();
    for argv0 in ["readsb", "/usr/bin/viewadsb", "a/b/", "xviewadsby"] {
        for args in [
            &["--help"][..],
            &["-?"][..],
            &["--usage"][..],
            &["--version"][..],
            &["-V"][..],
            &["--help", "extra"][..],
            &["-?", "x"][..],
            &["--usage", "x"][..],
            &["--version", "foo"][..],
            &["-V", "x"][..],
            &["--quiet", "--help"][..],
        ] {
            let capture = run_reference(&reference, argv0, args, Ordering::Permute)?;
            let parsed = parse_full(argv_with(argv0, args), Ordering::Permute);
            let label = format!("{argv0} {args:?}");

            let ours_code = match parsed.outcome {
                ArgpOutcome::Exit(code) => Some(i32::from(code)),
                ArgpOutcome::Failed => Some(1),
                ArgpOutcome::Parsed | ArgpOutcome::Snip(_) => None,
            };
            if capture.exit_status.code() != ours_code {
                failures.push(format!(
                    "{label}: exit {:?} vs ours {ours_code:?}",
                    capture.exit_status
                ));
            }
            if capture.stdout != parsed.console.out {
                failures.push(format!("{label}: stdout differs"));
            }

            let is_version = matches!(args.first(), Some(&"--version" | &"-V"));
            if is_version {
                // The version string is deliberately different; compare its
                // shape: one `readsb version: ...` line.
                let shaped = |stderr: &[u8]| {
                    stderr.starts_with(b"readsb version: ")
                        && stderr.ends_with(b"\n")
                        && stderr.split(|&byte| byte == b'\n').count() == 2
                };
                if !shaped(&capture.stderr) || !shaped(&parsed.console.err) {
                    failures.push(format!("{label}: version line shape differs"));
                }
            } else if args
                .first()
                .is_some_and(|arg| matches!(*arg, "--help" | "-?" | "--usage"))
            {
                if !capture.stderr.is_empty() || !parsed.console.err.is_empty() {
                    failures.push(format!("{label}: unexpected stderr"));
                }
            } else {
                // `--quiet --help`: a getopt error, whose full stderr
                // has the two-line tail 02.10 adds.
                let (head, _) = split_failure_tail(&capture.stderr)?;
                if head != parsed.console.err {
                    failures.push(format!("{label}: stderr differs"));
                }
            }
        }
    }
    if failures.is_empty() {
        Ok(())
    } else {
        Err(failures.join("\n"))
    }
}
