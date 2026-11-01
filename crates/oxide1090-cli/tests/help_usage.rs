// Copyright (C) 2026 Fred Clausen
// SPDX-License-Identifier: GPL-3.0-or-later

//! `render_help` and `render_usage` against the C reference's `--help` and
//! `--usage`, byte for byte, for a matrix of `argv[0]` values.
//!
//! Each `argv[0]` is passed to the reference through `oxide1090-difftest`'s
//! `Invocation::argv0`, so the reference picks its personality and prints its
//! program name exactly as it would when invoked that way. The Rust side is
//! given only what the binary will have: `Personality::from_argv0(argv0)` and
//! `basename(argv0)`.
//!
//! Skipped, not failed, when `OXIDE1090_READSB_REFERENCE` is unset, so
//! `cargo test` outside the Nix dev shell still passes. The skip is reported
//! with `eprintln!`: test code may print, `oxide1090-log` remains the only
//! production output path.

use std::ffi::OsString;
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use oxide1090_cli::{Personality, basename, render_help, render_usage};
use oxide1090_difftest::{Invocation, Reference, run};

const TIMEOUT: Duration = Duration::from_secs(10);

const ARGV0_MATRIX: &[&str] = &[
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

/// A description of the first line at which `actual` departs from
/// `expected`, or of a length-only difference.
fn first_difference(expected: &[u8], actual: &[u8]) -> String {
    let expected_text = String::from_utf8_lossy(expected);
    let actual_text = String::from_utf8_lossy(actual);
    let mut expected_lines = expected_text.split('\n');
    let mut actual_lines = actual_text.split('\n');
    let mut number = 1_usize;
    loop {
        match (expected_lines.next(), actual_lines.next()) {
            (Some(left), Some(right)) if left == right => number += 1,
            (None, None) => {
                return format!(
                    "same lines, different bytes ({} vs {})",
                    expected.len(),
                    actual.len()
                );
            }
            (left, right) => {
                return format!(
                    "line {number}:
  reference: {left:?}
  rust:      {right:?}"
                );
            }
        }
    }
}

fn scratch_dir() -> Result<PathBuf, String> {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let id = COUNTER.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!(
        "oxide1090-cli-help-usage-{}-{id}",
        std::process::id()
    ));
    fs::create_dir_all(&dir).map_err(|err| format!("creating {}: {err}", dir.display()))?;
    Ok(dir)
}

/// Runs the reference with `flag` under `argv0` and compares its stdout with
/// `render(personality, basename)`. `Ok(None)` when they are identical.
fn check(
    reference: &Reference,
    argv0: &str,
    flag: &str,
    render: fn(Personality, &[u8]) -> Vec<u8>,
) -> Result<Option<String>, String> {
    let workdir = scratch_dir()?;
    let mut invocation = Invocation::new(vec![OsString::from(flag)], workdir.clone());
    invocation.timeout = TIMEOUT;
    invocation.argv0 = Some(OsString::from(argv0));
    let capture = run(reference.path(), &invocation)
        .map_err(|err| format!("running the reference with argv0 {argv0:?}: {err}"))?;
    drop(fs::remove_dir_all(&workdir));

    if !capture.exit_status.success() {
        return Ok(Some(format!(
            "argv0 {argv0:?} {flag}: exit status {:?}",
            capture.exit_status
        )));
    }
    let argv0_bytes = argv0.as_bytes();
    let expected = render(Personality::from_argv0(argv0_bytes), basename(argv0_bytes));
    if capture.stdout == expected {
        Ok(None)
    } else {
        Ok(Some(format!(
            "argv0 {argv0:?} {flag}: {}",
            first_difference(&capture.stdout, &expected)
        )))
    }
}

fn run_matrix(
    reference: &Reference,
    flag: &str,
    render: fn(Personality, &[u8]) -> Vec<u8>,
) -> Result<(), String> {
    let mut failures = Vec::new();
    for argv0 in ARGV0_MATRIX {
        if let Some(message) = check(reference, argv0, flag, render)? {
            failures.push(message);
        }
    }
    if failures.is_empty() {
        Ok(())
    } else {
        Err(failures.join("\n"))
    }
}

/// The reference binary, or an early `return Ok(())` from the calling test
/// after reporting the skip. A macro, not a function, so the `eprintln!` sits
/// in the test function itself, where `clippy.toml`'s `allow-print-in-tests`
/// applies.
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
fn help_matches_the_reference_for_every_argv0() -> Result<(), String> {
    let reference = reference_or_skip!();
    run_matrix(&reference, "--help", render_help)
}

#[test]
fn usage_matches_the_reference_for_every_argv0() -> Result<(), String> {
    let reference = reference_or_skip!();
    run_matrix(&reference, "--usage", render_usage)
}

#[test]
fn first_difference_names_the_first_differing_line() {
    let report = first_difference(b"a\nb\nc", b"a\nB\nc");
    assert!(report.contains("line 2"), "{report}");
    assert!(
        report.contains("\"b\"") && report.contains("\"B\""),
        "{report}"
    );
    let report = first_difference(b"a\nb", b"a\nb\nc");
    assert!(report.contains("line 3"), "{report}");
}
