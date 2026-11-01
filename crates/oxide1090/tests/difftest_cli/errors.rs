// Copyright (C) 2026 Fred Clausen
// SPDX-License-Identifier: GPL-3.0-or-later

//! Every getopt diagnostic, and positional arguments. Each list fails to parse, so the reference
//! never starts its runtime, under either personality (an option that viewadsb's smaller table
//! lacks is itself an unrecognised-option failure).
//!
//! A diagnostic embeds the raw `argv[0]`, and so does the `Try` line and `invoked by:`.

use crate::support::{ARGV0_BOTH, ARGV0_MATRIX, assert_identical, under_all};

#[test]
fn getopt_diagnostics_match_the_reference() {
    let cases = under_all(
        ARGV0_BOTH,
        &[
            &["--bogus"],
            &["-x"],
            &["-l"],
            &["-abc"],
            &["--quiet", "-V"],
            &["--he"],
            &["--he=5"],
            &["--stat"],
            &["--beast-seri"],
            &["--net-"],
            &["--lat"],
            &["--lo"],
            &["--device-type"],
            &["--quiet=x"],
            &["--qui=x"],
            &["extra", "--help"],
            &["--quiet", "--help"],
            &["--help=1"],
            &["--filter-df=1"],
            &["--filter-DF=1", "--bogus"],
            &["--usage=1"],
            &["--version=1"],
            &["--=5"],
        ],
    );
    assert_identical(&cases);
}

#[test]
fn diagnostics_embed_the_raw_argv0() {
    let cases = under_all(
        ARGV0_MATRIX,
        &[&["--bogus"], &["-x"], &["--lat"], &["--he"]],
    );
    assert_identical(&cases);
}

#[test]
fn positionals_fail_silently_after_the_tail_lines() {
    let cases = under_all(
        ARGV0_BOTH,
        &[
            &["foo"],
            &["-"],
            &["--", "--quiet"],
            &["foo", "bar"],
            &["--quiet", "foo"],
            &["--", "--help"],
            &[""],
        ],
    );
    assert_identical(&cases);
}
