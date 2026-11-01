// Copyright (C) 2026 Fred Clausen
// SPDX-License-Identifier: GPL-3.0-or-later

//! The messages `parse_opt` and its helpers print: connector, device-type, ordering, mismatch and
//! `--write-state-every` errors. Each list fails under `readsb`; under the viewadsb personality
//! these options are mostly absent from its table, so they fail as unrecognised options, which is
//! still a failure and never reaches the runtime.

use crate::support::{ARGV0_BOTH, assert_identical, under_all};

#[test]
fn connector_errors_match_the_reference() {
    let cases = under_all(
        ARGV0_BOTH,
        &[
            &["--net-connector=foo"],
            &["--net-connector=1.2.3.4,30005,nope"],
            &["--net-connector=1.2.3.4,0,beast_in"],
            &["--net-connector", "foo"],
            &["--net-connector="],
        ],
    );
    assert_identical(&cases);
}

#[test]
fn device_type_errors_match_the_reference() {
    let cases = under_all(
        ARGV0_BOTH,
        &[
            &["--device-type", "bogus"],
            &["--device-type", "rtlsdr"],
            &["--device-type=BOGUS"],
            &["--device-type="],
            &["--ifile", "/dev/null", "--device-type", "ifile"],
            &["--device-type", "ifile", "--beast-crc-off"],
            &["--device-type", "none", "--beast-crc-off"],
        ],
    );
    assert_identical(&cases);
}

#[test]
fn write_state_every_below_the_minimum_exits_without_the_tail() {
    let cases = under_all(
        ARGV0_BOTH,
        &[&["--write-state-every=5"], &["--write-state-every=abc"]],
    );
    assert_identical(&cases);
}
