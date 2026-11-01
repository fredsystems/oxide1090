// Copyright (C) 2026 Fred Clausen
// SPDX-License-Identifier: GPL-3.0-or-later

//! `--snip` over the fixtures in `tests/fixtures/`: stdin comes from the fixture, and stdout must
//! match byte for byte.
//!
//! - `snip_noise.bin`: 4096 bytes of deterministic noise.
//! - `snip_quiet.bin`: 4096 bytes with quiet runs longer than 32 pairs, a run of exactly 32, a
//!   pair with one loud sample, and near-zero jitter.
//! - `snip_edges.bin`: 4096 bytes of samples at `127 +- k` for the boundary values of each level.
//! - `snip_odd.bin`: 4097 bytes, so the final byte is unpaired.
//!
//! `--snip` is a `readsb` table option only (viewadsb has no such option).

use crate::support::{ARGV0_READSB, Case, assert_identical};

const FIXTURES: &[(&str, &[u8])] = &[
    (
        "snip_noise.bin",
        include_bytes!("../fixtures/snip_noise.bin"),
    ),
    (
        "snip_quiet.bin",
        include_bytes!("../fixtures/snip_quiet.bin"),
    ),
    (
        "snip_edges.bin",
        include_bytes!("../fixtures/snip_edges.bin"),
    ),
    ("snip_odd.bin", include_bytes!("../fixtures/snip_odd.bin")),
];

const LEVELS: &[&str] = &["0", "1", "5", "127", "200"];

fn cases(forms: fn(&str) -> Vec<String>) -> Vec<Case> {
    let mut cases = Vec::new();
    for argv0 in ARGV0_READSB {
        for (_, bytes) in FIXTURES {
            for level in LEVELS {
                let args = forms(level);
                let args = args.iter().map(String::as_str).collect::<Vec<_>>();
                cases.push(Case::new(argv0, &args).stdin(bytes.to_vec()));
            }
        }
    }
    cases
}

#[test]
fn snip_with_a_separate_level_argument_matches_the_reference() {
    assert_identical(&cases(|level| vec!["--snip".to_owned(), level.to_owned()]));
}

#[test]
fn snip_with_an_equals_level_matches_the_reference() {
    assert_identical(&cases(|level| vec![format!("--snip={level}")]));
}

#[test]
fn snip_with_an_empty_input_matches_the_reference() {
    let cases = ARGV0_READSB
        .iter()
        .flat_map(|argv0| {
            LEVELS
                .iter()
                .map(|level| Case::new(argv0, &["--snip", level]).stdin(Vec::new()))
        })
        .collect::<Vec<_>>();
    assert_identical(&cases);
}
