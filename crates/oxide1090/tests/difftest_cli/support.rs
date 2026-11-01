// Copyright (C) 2026 Fred Clausen
// SPDX-License-Identifier: GPL-3.0-or-later

//! Running one command line through the `oxide1090` binary and the C reference, and comparing
//! everything an operator can observe.

use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use oxide1090_difftest::{
    Capture, Environment, Invocation, LogTimestamps, Reference, VersionLine, compare_with, run,
};

/// The `argv[0]` values most cases run under: both personalities, each under the reference's own
/// name and under oxide1090's.
pub(crate) const ARGV0_BOTH: &[&str] = &[
    "readsb",
    "oxide1090",
    "/usr/bin/viewadsb",
    "/usr/bin/oxide1090-viewadsb",
];

/// The `argv[0]` values for a command line that parses successfully as `readsb`. The viewadsb
/// personality is left out: it pre-seeds `--net`, so the reference would start connecting.
pub(crate) const ARGV0_READSB: &[&str] = &["readsb", "oxide1090"];

/// The wider `argv[0]` matrix of the help and usage tests: personality selection is a
/// case-sensitive `strstr` over the whole string, and the program name is the text after the last
/// `/`.
pub(crate) const ARGV0_MATRIX: &[&str] = &[
    "readsb",
    "oxide1090",
    "/usr/bin/viewadsb",
    "/usr/bin/oxide1090-viewadsb",
    "xviewadsby",
    "/home/viewadsb/bin/readsb",
    "VIEWADSB",
    "viewads",
    "a/b/",
    "",
];

/// The C reference, or `None` (with a message) when `OXIDE1090_READSB_REFERENCE` is unusable, so
/// that `cargo test` outside the Nix dev shell still passes.
pub(crate) fn reference() -> Option<Reference> {
    match Reference::from_env() {
        Ok(reference) => Some(reference),
        Err(err) => {
            eprintln!("skipping: the C reference is not usable ({err}); enter the Nix dev shell");
            None
        }
    }
}

/// One command line, as both programs will see it.
#[derive(Debug, Clone)]
pub(crate) struct Case {
    pub(crate) argv0: String,
    pub(crate) args: Vec<String>,
    pub(crate) posixly_correct: bool,
    pub(crate) stdin: Option<Vec<u8>>,
}

impl Case {
    pub(crate) fn new(argv0: &str, args: &[&str]) -> Self {
        Self {
            argv0: argv0.to_owned(),
            args: args.iter().map(|arg| (*arg).to_owned()).collect(),
            posixly_correct: false,
            stdin: None,
        }
    }

    pub(crate) const fn posixly_correct(mut self) -> Self {
        self.posixly_correct = true;
        self
    }

    pub(crate) fn stdin(mut self, bytes: Vec<u8>) -> Self {
        self.stdin = Some(bytes);
        self
    }

    fn describe(&self) -> String {
        let posix = if self.posixly_correct {
            " [POSIXLY_CORRECT=1]"
        } else {
            ""
        };
        format!("argv0 {:?} args {:?}{posix}", self.argv0, self.args)
    }
}

/// The two captures of one [`Case`]: the `oxide1090` binary's, then the reference's.
pub(crate) struct Pair {
    pub(crate) rust: Capture,
    pub(crate) reference: Capture,
}

fn scratch_dir() -> Result<PathBuf, String> {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let id = COUNTER.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!(
        "oxide1090-difftest-cli-{}-{id}",
        std::process::id()
    ));
    fs::create_dir_all(&dir).map_err(|err| format!("creating {}: {err}", dir.display()))?;
    Ok(dir)
}

fn environment(posixly_correct: bool) -> Environment {
    match Environment::deterministic() {
        Environment::Exact(mut pairs) if posixly_correct => {
            pairs.push((OsString::from("POSIXLY_CORRECT"), OsString::from("1")));
            Environment::Exact(pairs)
        }
        other => other,
    }
}

fn capture_in_fresh_dir(binary: &Path, case: &Case) -> Result<Capture, String> {
    let workdir = scratch_dir()?;
    let mut invocation = Invocation::new(
        case.args.iter().map(OsString::from).collect(),
        workdir.clone(),
    );
    invocation.argv0 = Some(OsString::from(&case.argv0));
    invocation.stdin.clone_from(&case.stdin);
    invocation.env = environment(case.posixly_correct);
    let result = run(binary, &invocation).map_err(|err| {
        format!(
            "running {} for {}: {err}",
            binary.display(),
            case.describe()
        )
    });
    drop(fs::remove_dir_all(&workdir));
    result
}

/// Runs `case` against the `oxide1090` binary and the reference, each in its own fresh working
/// directory.
pub(crate) fn run_pair(reference: &Reference, case: &Case) -> Result<Pair, String> {
    let rust = capture_in_fresh_dir(Path::new(env!("CARGO_BIN_EXE_oxide1090")), case)?;
    let reference = capture_in_fresh_dir(reference.path(), case)?;
    Ok(Pair { rust, reference })
}

/// Runs every case and panics, listing every mismatch, unless the two programs agree on exit
/// status, stdout, stderr and working-directory files after `LogTimestamps` and `VersionLine`.
pub(crate) fn assert_identical(cases: &[Case]) {
    let Some(reference) = reference() else {
        return;
    };
    let mut failures = Vec::new();
    for case in cases {
        match run_pair(&reference, case) {
            Ok(pair) => {
                let comparison =
                    compare_with(&pair.rust, &pair.reference, &[&LogTimestamps, &VersionLine]);
                if !comparison.is_identical() {
                    failures.push(format!(
                        "{}\n  (a = oxide1090, b = reference)\n{comparison}",
                        case.describe()
                    ));
                }
            }
            Err(message) => failures.push(message),
        }
    }
    eprintln!("difftest_cli: {} cases compared", cases.len());
    assert!(
        failures.is_empty(),
        "{} of {} cases differ from the reference:\n\n{}",
        failures.len(),
        cases.len(),
        failures.join("\n\n")
    );
}

/// `args` run under each of `argv0s`.
pub(crate) fn under(argv0s: &[&str], args: &[&str]) -> Vec<Case> {
    argv0s.iter().map(|argv0| Case::new(argv0, args)).collect()
}

/// `under`, for every list in `lists`.
pub(crate) fn under_all(argv0s: &[&str], lists: &[&[&str]]) -> Vec<Case> {
    lists.iter().flat_map(|args| under(argv0s, args)).collect()
}
