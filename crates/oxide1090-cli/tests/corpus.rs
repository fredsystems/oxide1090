// Copyright (C) 2026 Fred Clausen
// SPDX-License-Identifier: GPL-3.0-or-later

//! A generated corpus of 5,000 command-line argument lists, run through the C reference and through
//! the Rust parser (`Documents/PLAN_02_CLI.md`, subtask 02.13).
//!
//! `support/gen.rs` produces the lists deterministically (4,000 for `readsb`, 1,000 for
//! `viewadsb`, with a varied `argv[0]`). Two comparisons are made.
//!
//! 1. **Every list**, against the reference's real `parseCommandLine` and `configAfterParse`
//!    (`config_dump`, no `HARNESS_STAGE`) and `parse_command_line` + `after_parse` in process with a
//!    `BufferConsole` and `HostLimits::detect()`: the exit status, stderr after `LogTimestamps` and
//!    `VersionLine` on both sides, and, for a run that reaches the end, the `name=value` dump
//!    against `render_c_dump` (see `support/after_diff.rs`). `config_dump` never starts a runtime,
//!    so a list that parses and selects an input is as safe to run as any other.
//! 2. **Every list that exits during parsing** (Rust's `parse_command_line` returns an exit: a
//!    getopt diagnostic, a `parse_opt` error, `--help`, `--usage`, `--version`) and matched in 1,
//!    additionally against the whole C `readsb` reference binary and the `oxide1090` binary: exit
//!    status, stdout, stderr, and working-directory files, after `LogTimestamps` and `VersionLine`.
//!    A list that parses is never given to the reference binary, because it would start its
//!    runtime. The `oxide1090` binary is not a dependency of this crate; it is found at
//!    `<target dir>/debug/oxide1090` (`cargo build --workspace` makes it, and `cargo xtask ci`
//!    builds before it tests), and this half is skipped, with a message, when it does not exist.
//!
//! The work is spread over `available_parallelism` threads. Every mismatch is collected, and the
//! test fails listing the first twenty. Skipped, not failed, when `OXIDE1090_READSB_HARNESS` is
//! unset; the skip is reported with `eprintln!`, which test code may do.
//!
//! Never generated: `--snip` (it reads stdin) and `--write-json-globe-index` (the reference
//! segfaults on any failure after it, a recorded gap with its own test in the binary's
//! differential tests). A list on which `config_dump` is nonetheless killed that way is reported
//! as a leak of the exclusion, not as a known gap.

mod support;

#[path = "support/after_diff.rs"]
mod after_diff;

#[path = "support/gen.rs"]
mod generator;

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::fs;
use std::num::NonZero;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use oxide1090_cli::{
    AfterParse, BufferConsole, CommandLine, HostLimits, after_parse, parse_command_line,
};
use oxide1090_difftest::{Invocation, LogTimestamps, Reference, VersionLine, compare_with, run};

use after_diff::{Verdict, compare, plain_env};
use generator::{Fixtures, READSB_LISTS, VIEWADSB_LISTS, corpus};

/// How many mismatches the failure message lists.
const SHOWN: usize = 20;

/// The fewest lists that must reach the end of `configAfterParse` and the fewest that must exit
/// while parsing; a generator change that starves either half fails the test.
const MIN_RUNNING: usize = 500;
const MIN_PARSE_EXITS: usize = 1_000;

/// Where a list ended, on the Rust side.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Stage {
    /// `parse_command_line` and `after_parse` both returned: the runtime would start.
    Run,
    /// `after_parse` exited, with this status.
    AfterParseExit(u8),
    /// `parse_command_line` exited, with this status.
    ParseExit(u8),
    /// `--snip`.
    Snip,
}

impl Stage {
    fn label(self) -> String {
        match self {
            Self::Run => "parsed, reached the end of configAfterParse".to_owned(),
            Self::AfterParseExit(code) => format!("exited in configAfterParse with {code}"),
            Self::ParseExit(code) => format!("exited while parsing with {code}"),
            Self::Snip => "snip".to_owned(),
        }
    }
}

fn stage_of(list: &[String]) -> Stage {
    let argv: Vec<Vec<u8>> = list.iter().map(|arg| arg.as_bytes().to_vec()).collect();
    let host = HostLimits::detect();
    let mut console = BufferConsole::default();
    match parse_command_line(argv, &host, &plain_env(), &mut console) {
        CommandLine::Exit(code) => Stage::ParseExit(code),
        CommandLine::Snip(_) => Stage::Snip,
        CommandLine::Parsed(config) => match after_parse(*config, &host, &mut console) {
            AfterParse::Run(_) => Stage::Run,
            AfterParse::Exit(code) => Stage::AfterParseExit(code),
        },
    }
}

/// The scratch tree: fixtures for the generator and a fresh working directory per child process.
struct Scratch {
    root: PathBuf,
    fixtures: Fixtures,
}

impl Scratch {
    fn create() -> Result<Self, String> {
        let root =
            std::env::temp_dir().join(format!("oxide1090-cli-corpus-{}", std::process::id()));
        drop(fs::remove_dir_all(&root));
        let fixture_dir = root.join("fixtures");
        fs::create_dir_all(&fixture_dir)
            .map_err(|err| format!("creating {}: {err}", fixture_dir.display()))?;
        fs::create_dir_all(root.join("work"))
            .map_err(|err| format!("creating {}: {err}", root.join("work").display()))?;
        let mut uuid_files = Vec::new();
        for (name, content) in uuid_file_contents() {
            let path = fixture_dir.join(name);
            fs::write(&path, content)
                .map_err(|err| format!("writing {}: {err}", path.display()))?;
            uuid_files.push(path.to_string_lossy().into_owned());
        }
        Ok(Self {
            root,
            fixtures: Fixtures {
                dir: fixture_dir.to_string_lossy().into_owned(),
                uuid_files,
            },
        })
    }

    /// A new, empty working directory.
    fn workdir(&self) -> Result<PathBuf, String> {
        static COUNTER: AtomicU64 = AtomicU64::new(0);
        let id = COUNTER.fetch_add(1, Ordering::Relaxed);
        let dir = self.root.join("work").join(id.to_string());
        fs::create_dir_all(&dir).map_err(|err| format!("creating {}: {err}", dir.display()))?;
        Ok(dir)
    }
}

/// `--uuid-file` fixtures of varying sizes: empty, shorter than a UUID, exactly one (with and
/// without its newline), and longer.
fn uuid_file_contents() -> Vec<(&'static str, Vec<u8>)> {
    let uuid = b"01234567-89ab-cdef-0123-456789abcdef";
    let mut with_newline = uuid.to_vec();
    with_newline.push(b'\n');
    let filler = |length: usize| -> Vec<u8> {
        b"0123456789abcdef"
            .iter()
            .copied()
            .cycle()
            .take(length)
            .collect()
    };
    vec![
        ("empty", Vec::new()),
        ("one", filler(1)),
        ("short", filler(8)),
        ("sixteen", filler(16)),
        ("uuid36", uuid.to_vec()),
        ("uuid37", with_newline),
        ("sixty-four", filler(64)),
        ("kilo", filler(1_000)),
        ("large", filler(100_000)),
    ]
}

/// Runs `job` for every index below `count` over all available CPUs and returns the results in
/// index order.
fn parallel<T, F>(count: usize, job: F) -> Result<Vec<T>, String>
where
    T: Send,
    F: Fn(usize) -> T + Sync,
{
    let next = AtomicUsize::new(0);
    let workers = thread::available_parallelism().map_or(1, NonZero::get);
    thread::scope(|scope| {
        let handles: Vec<_> = (0..workers)
            .map(|_| {
                scope.spawn(|| {
                    let mut done = Vec::new();
                    loop {
                        let index = next.fetch_add(1, Ordering::Relaxed);
                        if index >= count {
                            return done;
                        }
                        done.push((index, job(index)));
                    }
                })
            })
            .collect();
        let mut all = Vec::with_capacity(count);
        for handle in handles {
            let done = handle
                .join()
                .map_err(|_| "a worker thread panicked".to_owned())?;
            all.extend(done);
        }
        all.sort_by_key(|(index, _)| *index);
        Ok(all.into_iter().map(|(_, value)| value).collect())
    })
}

/// Runs `list` as `program` would be started (`argv[0]` first) in a fresh working directory.
fn capture(
    program: &Path,
    list: &[String],
    workdir: PathBuf,
) -> Result<oxide1090_difftest::Capture, String> {
    let mut invocation =
        Invocation::new(list.iter().skip(1).map(OsString::from).collect(), workdir);
    invocation.argv0 = list.first().map(OsString::from);
    run(program, &invocation)
        .map_err(|err| format!("running {} with {list:?}: {err}", program.display()))
}

/// Compares the reference binary with the `oxide1090` binary on `list`; `Some(text)` when they
/// differ.
fn compare_binaries(
    scratch: &Scratch,
    reference: &Path,
    binary: &Path,
    list: &[String],
) -> Result<Option<String>, String> {
    let c = capture(reference, list, scratch.workdir()?)?;
    let rust = capture(binary, list, scratch.workdir()?)?;
    let comparison = compare_with(&c, &rust, &[&LogTimestamps, &VersionLine]);
    Ok(if comparison.is_identical() {
        None
    } else {
        Some(format!("{list:?}: binaries differ: {comparison}"))
    })
}

/// The path the `oxide1090` binary has once the workspace is built.
fn binary_path() -> PathBuf {
    let target = std::env::var_os("CARGO_TARGET_DIR").map_or_else(
        || Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target"),
        PathBuf::from,
    );
    target.join("debug").join("oxide1090")
}

/// What one run of the corpus found.
struct Report {
    lists: usize,
    readsb: usize,
    viewadsb: usize,
    stages: BTreeMap<Stage, usize>,
    mismatches: Vec<String>,
    binary_runs: usize,
    binary_skip: Option<String>,
    elapsed: Duration,
}

/// Runs both comparisons over the corpus.
fn run_corpus(
    harness: &oxide1090_difftest::Harness,
    scratch: &Scratch,
    lists: &[Vec<String>],
) -> Result<Report, String> {
    let started = Instant::now();
    let mut mismatches = Vec::new();

    let verdicts = parallel(lists.len(), |index| {
        let argv: Vec<&str> = lists
            .get(index)
            .map_or_else(Vec::new, |list| list.iter().map(String::as_str).collect());
        compare(harness, &argv)
    })?;
    let mut stages: BTreeMap<Stage, usize> = BTreeMap::new();
    let mut matched_parse_exits = Vec::new();
    for (index, (list, verdict)) in lists.iter().zip(verdicts).enumerate() {
        let stage = stage_of(list);
        *stages.entry(stage).or_default() += 1;
        match verdict {
            Ok(Verdict::Match) => {
                if matches!(stage, Stage::ParseExit(_)) {
                    matched_parse_exits.push(index);
                }
            }
            Ok(Verdict::KnownGap) => mismatches.push(format!(
                "{list:?}: the reference crashed in the --write-json-globe-index way; the generator must exclude it"
            )),
            Ok(Verdict::Mismatch(text)) | Err(text) => mismatches.push(text),
        }
    }

    let mut binary_runs = 0;
    let mut binary_skip = None;
    let binary = binary_path();
    match Reference::from_env() {
        Err(err) => binary_skip = Some(format!("OXIDE1090_READSB_REFERENCE is not usable ({err})")),
        Ok(_) if !binary.is_file() => {
            binary_skip = Some(format!(
                "{} does not exist; run `cargo build --workspace`",
                binary.display()
            ));
        }
        Ok(reference) => {
            let outcomes = parallel(matched_parse_exits.len(), |position| {
                let list = matched_parse_exits
                    .get(position)
                    .and_then(|index| lists.get(*index))
                    .ok_or_else(|| "a list index went missing".to_owned())?;
                compare_binaries(scratch, reference.path(), &binary, list)
            })?;
            binary_runs = outcomes.len();
            for outcome in outcomes {
                match outcome {
                    Ok(None) => {}
                    Ok(Some(text)) | Err(text) => mismatches.push(text),
                }
            }
        }
    }

    Ok(Report {
        lists: lists.len(),
        readsb: READSB_LISTS,
        viewadsb: VIEWADSB_LISTS,
        stages,
        mismatches,
        binary_runs,
        binary_skip,
        elapsed: started.elapsed(),
    })
}

#[test]
fn generated_argument_lists_match_the_reference() -> Result<(), String> {
    let harness = match oxide1090_difftest::Harness::from_env() {
        Ok(harness) => harness,
        Err(err) => {
            eprintln!(
                "skipping: OXIDE1090_READSB_HARNESS is not usable ({err}); \
                 enter the Nix dev shell (`direnv allow` / `nix develop`) to run this test"
            );
            return Ok(());
        }
    };
    let scratch = Scratch::create()?;
    let lists = corpus(&scratch.fixtures);
    let report = run_corpus(&harness, &scratch, &lists);
    drop(fs::remove_dir_all(&scratch.root));
    let report = report?;

    eprintln!(
        "corpus: {} lists ({} readsb, {} viewadsb)",
        report.lists, report.readsb, report.viewadsb
    );
    for (stage, count) in &report.stages {
        eprintln!("corpus:   {count:5} {}", stage.label());
    }
    match &report.binary_skip {
        Some(reason) => eprintln!("corpus: binary comparison skipped: {reason}"),
        None => eprintln!(
            "corpus: {} parse-exit lists also compared reference binary vs oxide1090 binary",
            report.binary_runs
        ),
    }
    eprintln!(
        "corpus: {} mismatches, {:.1} s",
        report.mismatches.len(),
        report.elapsed.as_secs_f64()
    );

    if !report.mismatches.is_empty() {
        let shown: Vec<&str> = report
            .mismatches
            .iter()
            .take(SHOWN)
            .map(String::as_str)
            .collect();
        return Err(format!(
            "{} mismatches in {} lists; the first {}:\n{}",
            report.mismatches.len(),
            report.lists,
            shown.len(),
            shown.join("\n")
        ));
    }
    let running = report.stages.get(&Stage::Run).copied().unwrap_or(0);
    let parse_exits: usize = report
        .stages
        .iter()
        .filter(|(stage, _)| matches!(stage, Stage::ParseExit(_)))
        .map(|(_, count)| *count)
        .sum();
    if report.lists != READSB_LISTS + VIEWADSB_LISTS
        || running < MIN_RUNNING
        || parse_exits < MIN_PARSE_EXITS
    {
        return Err(format!(
            "the generator is out of balance: {} lists, {running} reach the end, {parse_exits} exit while parsing",
            report.lists
        ));
    }
    Ok(())
}
