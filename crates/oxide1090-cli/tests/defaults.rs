// Copyright (C) 2026 Fred Clausen
// SPDX-License-Identifier: GPL-3.0-or-later

//! `Config::defaults` against the C reference's `configSetDefaults`, byte for byte.
//!
//! The oracle is the `config_dump` harness program run with `HARNESS_STAGE=defaults`, which prints
//! every configuration field right after `configSetDefaults`. The Rust side renders its own
//! `Config::defaults` in the same format (`support::c_dump::render_c_dump`). Both are run for the
//! `readsb` and `viewadsb` personalities: readsb picks the personality after the defaults are set,
//! so the two dumps must be identical.
//!
//! The host-derived `max_fds` comes from the same process limits on both sides:
//! `HostLimits::detect` reads what the child inherits. C's `WARNING:` lines about an unusable
//! limit, normally absent, are compared with what `Config::defaults` writes to the console.
//!
//! Skipped, not failed, when `OXIDE1090_READSB_HARNESS` is unset, so `cargo test` outside the Nix
//! dev shell still passes. The skip is reported with `eprintln!`: test code may print.

mod support;

use std::ffi::OsString;
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use oxide1090_cli::{BufferConsole, Config, HostLimits, Personality};
use oxide1090_difftest::{Environment, Harness, Invocation, run};

use support::c_dump::render_c_dump;

/// A description of the first line at which `actual` departs from `expected`, or of a
/// length-only difference.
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
  c harness: {left:?}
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
        "oxide1090-cli-defaults-{}-{id}",
        std::process::id()
    ));
    fs::create_dir_all(&dir).map_err(|err| format!("creating {}: {err}", dir.display()))?;
    Ok(dir)
}

/// The deterministic environment plus `HARNESS_STAGE=defaults`.
fn defaults_environment() -> Environment {
    let mut pairs = match Environment::deterministic() {
        Environment::Exact(pairs) => pairs,
        Environment::Inherit => Vec::new(),
    };
    pairs.push((OsString::from("HARNESS_STAGE"), OsString::from("defaults")));
    Environment::Exact(pairs)
}

/// Runs `config_dump` as `argv0` and compares it with `Config::defaults`. `Ok(None)` when they
/// are identical.
fn check(harness: &Harness, argv0: &str) -> Result<Option<String>, String> {
    let program = harness
        .program("config_dump")
        .map_err(|err| format!("locating config_dump: {err}"))?;
    let workdir = scratch_dir()?;
    let mut invocation = Invocation::new(Vec::new(), workdir.clone());
    invocation.argv0 = Some(OsString::from(argv0));
    invocation.env = defaults_environment();
    let capture = run(&program, &invocation)
        .map_err(|err| format!("running config_dump with argv0 {argv0:?}: {err}"))?;
    drop(fs::remove_dir_all(&workdir));

    if !capture.exit_status.success() {
        return Ok(Some(format!(
            "argv0 {argv0:?}: exit status {:?}",
            capture.exit_status
        )));
    }

    let mut console = BufferConsole::default();
    let config = Config::defaults(
        Personality::from_argv0(argv0.as_bytes()),
        &HostLimits::detect(),
        &mut console,
    );
    let rendered = render_c_dump(&config);

    if capture.stdout != rendered {
        return Ok(Some(format!(
            "argv0 {argv0:?}: stdout {}",
            first_difference(&capture.stdout, &rendered)
        )));
    }
    if capture.stderr != console.err {
        return Ok(Some(format!(
            "argv0 {argv0:?}: stderr {}",
            first_difference(&capture.stderr, &console.err)
        )));
    }
    Ok(None)
}

/// The harness directory, or an early `return Ok(())` from the calling test after reporting the
/// skip. A macro, not a function, so the `eprintln!` sits in the test function itself, where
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

#[test]
fn defaults_match_config_dump_for_readsb() -> Result<(), String> {
    let harness = harness_or_skip!();
    check(&harness, "readsb")?.map_or(Ok(()), Err)
}

#[test]
fn defaults_match_config_dump_for_viewadsb() -> Result<(), String> {
    let harness = harness_or_skip!();
    check(&harness, "viewadsb")?.map_or(Ok(()), Err)
}

#[test]
fn the_dump_has_the_241_lines_of_the_reference() {
    let limits = HostLimits::detect();
    let config = Config::defaults(Personality::Readsb, &limits, &mut BufferConsole::default());
    let rendered = render_c_dump(&config);
    assert_eq!(String::from_utf8_lossy(&rendered).lines().count(), 241);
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
