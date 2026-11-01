// Copyright (C) 2026 Fred Clausen
// SPDX-License-Identifier: GPL-3.0-or-later

//! `--structs` as `argv[1]`. Only the exit status and the first stderr line (the version line) are
//! compared. The reference then prints `x86_64` GCC struct sizes, which are not a compatibility
//! surface (`Documents/PLAN_02_CLI.md`): oxide1090's own structs are added by the tasks that
//! introduce them. The checks are direct assertions rather than a `compare_with`, since the
//! remaining stderr is expected to differ.

use oxide1090_difftest::{Capture, Normalise, VersionLine};

use crate::support::{ARGV0_BOTH, Case, reference, run_pair};

fn first_stderr_line(mut capture: Capture) -> String {
    VersionLine.normalise(&mut capture);
    let text = String::from_utf8_lossy(&capture.stderr).into_owned();
    text.split_inclusive('\n').next().unwrap_or("").to_owned()
}

#[test]
fn structs_matches_the_reference_in_exit_status_and_first_line() {
    let Some(reference) = reference() else {
        return;
    };
    let mut count = 0_usize;
    for argv0 in ARGV0_BOTH {
        for args in [&["--structs"][..], &["--structs", "--bogus", "extra"][..]] {
            let case = Case::new(argv0, args);
            let pair = run_pair(&reference, &case).expect("both programs run");
            assert_eq!(
                pair.rust.exit_status.code(),
                Some(0),
                "oxide1090 exit status for {case:?}"
            );
            assert_eq!(
                pair.rust.exit_status, pair.reference.exit_status,
                "exit status for {case:?}"
            );
            let rust_line = first_stderr_line(pair.rust);
            let reference_line = first_stderr_line(pair.reference);
            assert_eq!(
                rust_line, "readsb version: <version>\n",
                "oxide1090 first line for {case:?}"
            );
            assert_eq!(rust_line, reference_line, "first line for {case:?}");
            count += 1;
        }
    }
    eprintln!("difftest_cli: {count} cases compared");
}
