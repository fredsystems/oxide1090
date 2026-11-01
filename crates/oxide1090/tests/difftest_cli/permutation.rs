// Copyright (C) 2026 Fred Clausen
// SPDX-License-Identifier: GPL-3.0-or-later

//! GNU getopt permutation: the vector table of `Documents/PLAN_02_CLI.md` (02.6), as printed by
//! `invoked by:`, with and without `POSIXLY_CORRECT=1` (which stops option scanning at the first
//! non-option). Every list contains a positional or another failure, so each fails to parse.

use crate::support::{ARGV0_BOTH, Case, assert_identical, under};

const VECTORS: &[&[&str]] = &[
    &["a", "b", "--quiet", "c", "--bogus", "d"],
    &["a", "--quiet", "b", "--lat", "5", "c", "d", "--bogus"],
    &["a", "b", "c", "--quiet"],
    &["a", "--quiet", "--bogus"],
    &["a", "b", "--", "--quiet", "c"],
    &["a", "--quiet", "b", "--", "c", "--lat"],
    &["a", "b", "--lat", "5", "--quiet", "--quiet", "c"],
    &["a", "--lat"],
    &["--device-type=none", "foo", "--quiet"],
    &["--lat", "--", "--lon", "5", "x"],
    &["--quiet", "foo", "--bogus"],
    &["foo", "--help"],
    &["foo", "--version"],
];

fn posixly_correct_cases(lists: &[&[&str]]) -> Vec<Case> {
    lists
        .iter()
        .flat_map(|args| {
            ARGV0_BOTH
                .iter()
                .map(|argv0| Case::new(argv0, args).posixly_correct())
        })
        .collect()
}

#[test]
fn permutation_vectors_match_the_reference() {
    let cases = VECTORS
        .iter()
        .flat_map(|args| under(ARGV0_BOTH, args))
        .collect::<Vec<_>>();
    assert_identical(&cases);
}

#[test]
fn permutation_vectors_match_the_reference_under_posixly_correct() {
    assert_identical(&posixly_correct_cases(VECTORS));
}

#[test]
fn getopt_errors_match_the_reference_under_posixly_correct() {
    let lists: &[&[&str]] = &[
        &["--bogus"],
        &["--quiet", "--bogus"],
        &["--quiet", "-V"],
        &["--help"],
        &["--usage", "x"],
        &["--lat"],
        &["--net-"],
        &["foo"],
        &["-"],
        &["--", "--quiet"],
    ];
    assert_identical(&posixly_correct_cases(lists));
}
