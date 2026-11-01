// Copyright (C) 2026 Fred Clausen
// SPDX-License-Identifier: GPL-3.0-or-later

//! Exercises the harness against the real C readsb reference binary
//! (Task 01.12's `OXIDE1090_READSB_REFERENCE`), when it is available.
//!
//! Skipped, not failed, when the variable is unset, so `cargo test`
//! outside the Nix dev shell still passes. The skip is reported with
//! `eprintln!`, the same convention `oxide1090-tz`'s
//! `tests/system_zoneinfo.rs` uses for its own environment-dependent
//! skip: an integration test file under `tests/` is test code end to
//! end, so `clippy.toml`'s `allow-print-in-tests` exemption from the
//! workspace's `clippy::print_stderr` lint applies here. `oxide1090-log`
//! remains the only *production* output path.

use std::ffi::OsString;
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use oxide1090_difftest::{Invocation, Reference, compare, run};

const TIMEOUT: Duration = Duration::from_secs(10);

#[test]
fn reference_help_usage_and_self_comparison() {
    // Local helpers, not top-level functions, so clippy's `allow-expect-in-tests`
    // exemption (`clippy.toml`) recognises `fs::create_dir_all`'s `.expect()`
    // below as test code: the exemption looks for an enclosing `#[test]`
    // function, which a closure has and a free function at module scope does
    // not.
    let unique_workdir = |label: &str| -> PathBuf {
        static COUNTER: AtomicU64 = AtomicU64::new(0);
        let id = COUNTER.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "oxide1090-difftest-c-reference-{label}-{}-{id}",
            std::process::id()
        ));
        fs::create_dir_all(&dir).expect("creating a scratch workdir for the reference binary");
        dir
    };
    let invocation = |flag: &str, workdir: PathBuf| {
        let mut invocation = Invocation::new(vec![OsString::from(flag)], workdir);
        invocation.timeout = TIMEOUT;
        invocation
    };

    let reference = match Reference::from_env() {
        Ok(reference) => reference,
        Err(err) => {
            eprintln!(
                "skipping: OXIDE1090_READSB_REFERENCE is not usable ({err}); \
                 enter the Nix dev shell (`direnv allow` / `nix develop`) to run this test"
            );
            return;
        }
    };

    let help = run(
        reference.path(),
        &invocation("--help", unique_workdir("help")),
    )
    .expect("running the reference with --help");
    assert!(
        help.exit_status.success(),
        "--help exit status: {:?}",
        help.exit_status
    );
    assert!(!help.stdout.is_empty(), "--help produced no stdout");

    let usage = run(
        reference.path(),
        &invocation("--usage", unique_workdir("usage")),
    )
    .expect("running the reference with --usage");
    assert!(
        usage.exit_status.success(),
        "--usage exit status: {:?}",
        usage.exit_status
    );
    assert!(!usage.stdout.is_empty(), "--usage produced no stdout");

    let first = run(
        reference.path(),
        &invocation("--help", unique_workdir("self-a")),
    )
    .expect("running the reference a first time");
    let second = run(
        reference.path(),
        &invocation("--help", unique_workdir("self-b")),
    )
    .expect("running the reference a second time");
    let comparison = compare(&first, &second);
    assert!(comparison.is_identical(), "{comparison}");
}
