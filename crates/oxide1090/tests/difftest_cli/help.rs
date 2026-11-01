// Copyright (C) 2026 Fred Clausen
// SPDX-License-Identifier: GPL-3.0-or-later

//! `--help`, `-?`, `--usage`, `--version` and `-V`, alone and with one extra argument (exit 1),
//! and the `argv[0]` matrix: the viewadsb personality is chosen by a case-sensitive `strstr` over
//! the whole `argv[0]`, and the program name is the text after its last `/`.

use crate::support::{ARGV0_BOTH, ARGV0_MATRIX, assert_identical, under, under_all};

const FLAGS: &[&str] = &["--help", "-?", "--usage", "--version", "-V"];

#[test]
fn each_flag_alone_matches_the_reference() {
    let cases = FLAGS
        .iter()
        .flat_map(|flag| under(ARGV0_BOTH, &[flag]))
        .collect::<Vec<_>>();
    assert_identical(&cases);
}

#[test]
fn each_flag_with_one_extra_argument_matches_the_reference() {
    let cases = FLAGS
        .iter()
        .flat_map(|flag| under(ARGV0_BOTH, &[flag, "extra"]))
        .collect::<Vec<_>>();
    assert_identical(&cases);
}

#[test]
fn each_flag_with_several_extra_arguments_matches_the_reference() {
    let cases = FLAGS
        .iter()
        .flat_map(|flag| under(ARGV0_BOTH, &[flag, "--quiet", "--lat", "5"]))
        .collect::<Vec<_>>();
    assert_identical(&cases);
}

#[test]
fn help_and_usage_match_over_the_argv0_matrix() {
    let cases = under_all(ARGV0_MATRIX, &[&["--help"], &["--usage"], &["-?"]]);
    assert_identical(&cases);
}

#[test]
fn version_matches_over_the_argv0_matrix() {
    let cases = under_all(ARGV0_MATRIX, &[&["--version"], &["-V"]]);
    assert_identical(&cases);
}
