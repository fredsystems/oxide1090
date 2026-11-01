// Copyright (C) 2026 Fred Clausen
// SPDX-License-Identifier: GPL-3.0-or-later

//! Compares the Mode A/C tables and lookups against the C reference's, using
//! `tests/fixtures/modeac_tables.txt`: both 4096-entry tables dumped from
//! readsb's real `mode_ac.c` at the parity commit after `modeACInit()`.
//!
//! The fixture has two sections. `modeAToCTable index modeC` lists, per
//! index, the Mode C value in decimal (-9999 is `INVALID_ALTITUDE`).
//! `modeCToATable idx modeA` lists, per biased Mode C value, the Mode A value
//! as `%04x`. They are the C tables themselves, so the public tables
//! [`MODE_A_TO_C_TABLE`] and [`MODE_C_TO_A_TABLE`] are compared with them
//! directly, and the lookup functions are then checked against the same data.

use oxide1090_modeac::{
    INVALID_ALTITUDE, MODE_A_TO_C_TABLE, MODE_C_TO_A_TABLE, index_to_mode_a,
    internal_mode_a_to_mode_c, mode_a_to_index, mode_a_to_mode_c, mode_c_to_mode_a,
};

#[cfg(test)]
mod fixture {
    //! Fixture parsing. Under `cfg(test)` so the `expect`/`panic` exemptions
    //! for test code apply to it.

    const FIXTURE: &str = include_str!("fixtures/modeac_tables.txt");

    const TABLE_HEADER_A_TO_C: &str = "modeAToCTable index modeC";
    const TABLE_HEADER_C_TO_A: &str = "modeCToATable idx modeA";

    /// The two tables parsed from the fixture.
    pub(super) struct Reference {
        pub(super) mode_a_to_c: Vec<i32>,
        pub(super) mode_c_to_a: Vec<u32>,
    }

    /// Parses one section: after `header`, one `index value` line per entry,
    /// until the next header (or the end of the fixture).
    fn parse_section<T>(header: &str, parse: impl Fn(&str) -> T) -> Vec<T> {
        let mut lines = FIXTURE.lines();
        assert!(
            lines.by_ref().any(|line| line == header),
            "fixture has no `{header}` section"
        );
        let mut values = Vec::new();
        for line in lines {
            if line == TABLE_HEADER_A_TO_C || line == TABLE_HEADER_C_TO_A {
                break;
            }
            let (index, value) = line.split_once(' ').expect("`index value` line");
            assert_eq!(index.parse::<usize>().expect("index"), values.len());
            values.push(parse(value));
        }
        values
    }

    pub(super) fn reference() -> Reference {
        Reference {
            mode_a_to_c: parse_section(TABLE_HEADER_A_TO_C, |value| {
                value.parse().expect("decimal Mode C value")
            }),
            mode_c_to_a: parse_section(TABLE_HEADER_C_TO_A, |value| {
                u32::from_str_radix(value, 16).expect("hex Mode A value")
            }),
        }
    }
}

use fixture::reference;

#[test]
fn fixture_has_both_full_tables() {
    let reference = reference();
    assert_eq!(reference.mode_a_to_c.len(), 4096);
    assert_eq!(reference.mode_c_to_a.len(), 4096);
}

#[test]
fn mode_a_to_c_table_matches_c() {
    assert_eq!(MODE_A_TO_C_TABLE.as_slice(), reference().mode_a_to_c);
}

#[test]
fn mode_c_to_a_table_matches_c() {
    assert_eq!(MODE_C_TO_A_TABLE.as_slice(), reference().mode_c_to_a);
}

#[test]
fn internal_mode_a_to_mode_c_matches_c_for_every_index() {
    let reference = reference();
    for (index, expected) in (0_u32..).zip(&reference.mode_a_to_c) {
        let mode_a = index_to_mode_a(index);
        assert_eq!(
            internal_mode_a_to_mode_c(mode_a),
            *expected,
            "mode A {mode_a:04x} (index {index})"
        );
    }
}

#[test]
fn mode_a_to_mode_c_matches_c_for_every_index() {
    let reference = reference();
    for (index, expected) in (0_u32..).zip(&reference.mode_a_to_c) {
        let mode_a = index_to_mode_a(index);
        assert_eq!(
            mode_a_to_mode_c(mode_a),
            *expected,
            "mode A {mode_a:04x} (index {index})"
        );
    }
}

#[test]
fn mode_c_to_mode_a_matches_c_for_every_biased_value() {
    let reference = reference();
    for (biased, expected) in (0_i32..).zip(&reference.mode_c_to_a) {
        assert_eq!(
            mode_c_to_mode_a(biased - 13),
            *expected,
            "mode C {}",
            biased - 13
        );
    }
}

#[test]
fn exactly_1280_mode_a_codes_are_valid() {
    let valid = (0_u32..4096)
        .filter(|&index| internal_mode_a_to_mode_c(index_to_mode_a(index)) != INVALID_ALTITUDE)
        .count();
    assert_eq!(valid, 1280);
    assert_eq!(
        MODE_A_TO_C_TABLE
            .iter()
            .filter(|&&mode_c| mode_c != INVALID_ALTITUDE)
            .count(),
        1280
    );
}

#[test]
fn valid_mode_c_values_span_minus_12_to_1267() {
    let valid: Vec<i32> = MODE_A_TO_C_TABLE
        .iter()
        .copied()
        .filter(|&mode_c| mode_c != INVALID_ALTITUDE)
        .collect();
    assert_eq!(valid.iter().min(), Some(&-12));
    assert_eq!(valid.iter().max(), Some(&1267));
}

#[test]
fn every_valid_mode_c_value_has_exactly_one_mode_a_code() {
    let mut sorted: Vec<i32> = MODE_A_TO_C_TABLE
        .iter()
        .copied()
        .filter(|&mode_c| mode_c != INVALID_ALTITUDE)
        .collect();
    sorted.sort_unstable();
    let expected: Vec<i32> = (-12..=1267).collect();
    assert_eq!(sorted, expected);
}

#[test]
fn mode_a_round_trips_through_mode_c() {
    for index in 0_u32..4096 {
        let mode_a = index_to_mode_a(index);
        let mode_c = mode_a_to_mode_c(mode_a);
        if mode_c != INVALID_ALTITUDE {
            assert_eq!(mode_c_to_mode_a(mode_c), mode_a, "mode A {mode_a:04x}");
        }
    }
}

#[test]
fn mode_c_round_trips_through_mode_a() {
    for mode_c in -12..=1267 {
        let mode_a = mode_c_to_mode_a(mode_c);
        assert_ne!(mode_a, 0, "mode C {mode_c}");
        assert_eq!(mode_a_to_mode_c(mode_a), mode_c);
    }
}

#[test]
fn mode_c_outside_the_valid_range_maps_to_zero() {
    for mode_c in [-13, -100, 1268, 4000, i32::MIN, i32::MAX, i32::MAX - 12] {
        assert_eq!(mode_c_to_mode_a(mode_c), 0, "mode C {mode_c}");
    }
}

#[test]
fn lookup_ignores_bits_outside_the_mode_a_data_bits() {
    // The table lookup goes through `mode_a_to_index`, which drops them;
    // the internal decoder rejects them.
    let mode_a = index_to_mode_a(10);
    assert_eq!(mode_a_to_mode_c(mode_a), 1263);
    assert_eq!(mode_a_to_mode_c(mode_a | 0x8000), 1263);
    assert_eq!(mode_a_to_mode_c(mode_a | 0x0008), 1263);
    assert_eq!(mode_a_to_mode_c(mode_a | 0xFFFF_0000), 1263);
    assert_eq!(internal_mode_a_to_mode_c(mode_a | 0x8000), INVALID_ALTITUDE);
    assert_eq!(
        internal_mode_a_to_mode_c(mode_a | 0xFFFF_0000),
        INVALID_ALTITUDE
    );
}

#[test]
fn known_altitudes() {
    // Mode A 0x0040 (only C4 set) is the lowest altitude, -1200 ft.
    assert_eq!(mode_a_to_mode_c(0x0010), -8);
    assert_eq!(mode_a_to_mode_c(0x0040), -12);
    assert_eq!(mode_c_to_mode_a(-12), 0x0040);
    assert_eq!(mode_a_to_index(0x0040), 32);
    assert_eq!(mode_a_to_mode_c(0x0000), INVALID_ALTITUDE);
    assert_eq!(INVALID_ALTITUDE, -9999);
}

#[test]
fn index_and_mode_a_round_trip() {
    for index in 0_u32..4096 {
        let mode_a = index_to_mode_a(index);
        assert_eq!(mode_a & !0x7777, 0, "index {index}");
        assert_eq!(mode_a_to_index(mode_a), index);
    }
}
