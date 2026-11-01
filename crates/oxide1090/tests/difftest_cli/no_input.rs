// Copyright (C) 2026 Fred Clausen
// SPDX-License-Identifier: GPL-3.0-or-later

//! Lists that parse and then stop at `No networking or SDR input selected, exiting!`: the one
//! deterministic immediate exit of the reference, which opens no device and no socket.
//!
//! Only the `readsb` personality is run (`readsb`, `oxide1090`). The viewadsb personality pre-seeds
//! `--net`, so a viewadsb list that parses would make the reference connect to `127.0.0.1:30005`
//! and run until killed. Lists that name an option viewadsb lacks (`--device-type`) fail to parse
//! under it and are the only viewadsb lists run here.

use crate::support::{ARGV0_BOTH, ARGV0_READSB, assert_identical, under_all};

#[test]
fn the_no_input_exit_matches_the_reference() {
    let cases = under_all(
        ARGV0_READSB,
        &[
            &[],
            &["--quiet"],
            &["--lat", "5", "--lon", "6"],
            &["--lat", "91", "--lon", "5"],
            &["--lat", "nan"],
            &["--lat", "48.5", "--lon", "2", "--max-range", "100"],
            &["--filter-DF=17,20"],
            &["--debug=A"],
            &["--debug=Zq"],
            &["--devel=lastStatus"],
            &["--"],
            &["--lat", "--", "--lon", "5"],
        ],
    );
    assert_identical(&cases);
}

#[test]
fn an_explicit_device_type_none_matches_the_reference() {
    let cases = under_all(
        ARGV0_READSB,
        &[
            &["--device-type=none"],
            &["--device-type", "none"],
            &["--quiet", "--device-type=none"],
            &["--device-type=NONE"],
        ],
    );
    assert_identical(&cases);
}

#[test]
fn device_type_lists_fail_under_the_viewadsb_personality() {
    let cases = under_all(
        ARGV0_BOTH,
        &[&["--device-type=none"], &["--quiet", "--device-type=none"]],
    );
    assert_identical(&cases);
}

#[test]
fn a_missing_uuid_file_is_not_fatal() {
    // The error text has no trailing newline, so `invoked by:` follows it on the same line. A
    // relative path keeps the working directory (different on each side) out of the message.
    let cases = under_all(
        ARGV0_READSB,
        &[
            &["--uuid-file=no-such-dir/uuid"],
            &["--uuid-file", "/nonexistent/oxide1090-uuid"],
            &["--uuid-file="],
        ],
    );
    assert_identical(&cases);
}

#[test]
fn a_missing_uuid_file_fails_under_the_viewadsb_personality() {
    let cases = under_all(
        &["/usr/bin/viewadsb", "/usr/bin/oxide1090-viewadsb"],
        &[&["--uuid-file=no-such-dir/uuid"]],
    );
    assert_identical(&cases);
}
