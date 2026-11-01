// Copyright (C) 2026 Fred Clausen
// SPDX-License-Identifier: GPL-3.0-or-later

//! The one known behavioural gap in this surface (`COMPAT_GAPS`, subtask 02.14), asserted rather
//! than compared.
//!
//! After `--write-json-globe-index`, the C reference segfaults inside `cleanup_and_exit`, both on a
//! parse failure (after printing both tail lines) and on the `No networking or SDR input selected`
//! exit. oxide1090 does not reproduce a crash: it exits 1. Everything else, stdout, stderr, and the
//! working-directory files, is identical after normalisation.
//!
//! This is why no other test combines `--write-json-globe-index` with a failure or the no-input
//! exit.

use std::os::unix::process::ExitStatusExt as _;
use std::process::ExitStatus;

use oxide1090_difftest::{LogTimestamps, Normalise, VersionLine};

use crate::support::{ARGV0_READSB, Case, reference, run_pair};

const SIGSEGV: i32 = 11;
const SHELL_SIGSEGV_STATUS: i32 = 128 + SIGSEGV;

fn segfaulted(status: ExitStatus) -> bool {
    status.signal() == Some(SIGSEGV) || status.code() == Some(SHELL_SIGSEGV_STATUS)
}

#[test]
fn compat_gap_c_segfaults_after_write_json_globe_index() {
    let Some(reference) = reference() else {
        return;
    };
    let lists: &[&[&str]] = &[
        &["--write-json-globe-index"],
        &["--write-json-globe-index", "--bogus"],
        &["--write-json-globe-index", "foo"],
        &["--write-json-globe-index", "--lat", "5", "--lon", "6"],
    ];
    let mut count = 0_usize;
    for argv0 in ARGV0_READSB {
        for args in lists {
            let case = Case::new(argv0, args);
            let mut pair = run_pair(&reference, &case).expect("both programs run");
            assert!(
                segfaulted(pair.reference.exit_status),
                "the reference should crash for {case:?}, got {:?}",
                pair.reference.exit_status
            );
            assert_eq!(
                pair.rust.exit_status.code(),
                Some(1),
                "oxide1090 exits 1 instead of crashing for {case:?}"
            );
            for capture in [&mut pair.rust, &mut pair.reference] {
                LogTimestamps.normalise(capture);
                VersionLine.normalise(capture);
            }
            assert_eq!(
                pair.rust.stdout, pair.reference.stdout,
                "stdout for {case:?}"
            );
            assert_eq!(
                String::from_utf8_lossy(&pair.rust.stderr),
                String::from_utf8_lossy(&pair.reference.stderr),
                "stderr for {case:?}"
            );
            assert_eq!(pair.rust.files, pair.reference.files, "files for {case:?}");
            count += 1;
        }
    }
    eprintln!("difftest_cli: {count} cases compared");
}
