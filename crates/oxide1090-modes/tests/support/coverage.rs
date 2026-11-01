// Copyright (C) 2026 Fred Clausen
// SPDX-License-Identifier: GPL-3.0-or-later

//! What the C output reached, so a generator that stops reaching a path
//! fails the suite instead of quietly comparing less.

use std::collections::{HashMap, HashSet};
use std::fmt::Write as _;
use std::sync::LazyLock;

/// The fields whose values the coverage tally counts.
const TALLIED: &[&str] = &[
    "msgtype",
    "metype",
    "mesub",
    "addrtype",
    "source",
    "cpr_type",
    "heading_type",
    "airground",
    "commb_format",
    "correctedbits",
    "garbage",
    "emergency",
    "category",
    "nav.heading_type",
    "nav.altitude_source",
    "nav.modes",
    "accuracy.sil_type",
    "opstatus.version",
    "opstatus.tah",
    "opstatus.hrd",
    "alt_q_bit",
    "squawk_valid",
    "acas_ra_valid",
    "callsign_valid",
    "category_valid",
    "gs_valid",
    "heading_valid",
    "cpr_valid",
    "cpr_odd",
    "baro_alt_valid",
    "geom_alt_valid",
    "baro_rate_valid",
    "geom_rate_valid",
    "geom_delta_valid",
    "ias_valid",
    "tas_valid",
    "emergency_valid",
    "spi",
    "alert",
    "opstatus.valid",
    "opstatus.cc_lw_valid",
    "opstatus.cc_tc",
    "nav.modes_valid",
    "nav.qnh_valid",
    "nav.heading_valid",
    "nav.mcp_altitude_valid",
    "nav.fms_altitude_valid",
    "accuracy.nac_p_valid",
    "accuracy.nac_v_valid",
    "accuracy.nic_a_valid",
    "accuracy.nic_b_valid",
    "accuracy.nic_c_valid",
    "accuracy.nic_baro_valid",
    "accuracy.gva_valid",
    "accuracy.sda_valid",
    "accuracy.sil",
    "geom_delta",
    "gs.v0",
    "baro_alt_unit",
    "squawkDec",
];

static TALLIED_SET: LazyLock<HashSet<&'static str>> =
    LazyLock::new(|| TALLIED.iter().copied().collect());

/// How many C blocks had each tallied `name=value`, plus the `result`
/// lines, the Mode A/C blocks, and the total of the `cpr_filtered` counts
/// the sequences ended with (the counter only grows within a sequence).
#[derive(Default)]
pub(crate) struct Coverage {
    counts: HashMap<String, usize>,
    cpr_filtered_total: u64,
}

impl Coverage {
    fn bump(&mut self, key: &str) {
        if let Some(count) = self.counts.get_mut(key) {
            *count += 1;
        } else {
            self.counts.insert(key.to_owned(), 1);
        }
    }

    /// Tallies one `decode_dump` block.
    pub(crate) fn tally(&mut self, block: &[u8]) {
        let text = String::from_utf8_lossy(block);
        let mut key = String::new();
        for line in text.lines() {
            if line == "modeac" {
                self.bump("modeac");
            } else if let Some(result) = line.strip_prefix("result ") {
                key.clear();
                write!(key, "result {result}").expect("writing to a String");
                self.bump(&key);
            } else if let Some((name, value)) = line.split_once('=') {
                if name == "cpr_filtered" {
                    self.cpr_filtered_total =
                        self.cpr_filtered_total.max(value.parse().unwrap_or(0));
                } else if TALLIED_SET.contains(name) {
                    key.clear();
                    write!(key, "{name}={value}").expect("writing to a String");
                    self.bump(&key);
                }
            }
        }
    }

    pub(crate) fn add(&mut self, other: Self) {
        for (key, count) in other.counts {
            *self.counts.entry(key).or_default() += count;
        }
        self.cpr_filtered_total += other.cpr_filtered_total;
    }

    fn count(&self, key: &str) -> usize {
        self.counts.get(key).copied().unwrap_or(0)
    }
}

impl Coverage {
    /// Asserts that `key` was reached at least `at_least` times.
    fn reached(&self, key: &str, at_least: usize) {
        let count = self.count(key);
        eprintln!("  reached {key}: {count}");
        assert!(count >= at_least, "{key} reached only {count} times");
    }

    /// Asserts the same of every `prefix` + value.
    fn reached_all<const N: usize>(&self, prefix: &str, values: [&str; N], at_least: usize) {
        for value in values {
            self.reached(&format!("{prefix}{value}"), at_least);
        }
    }
}

/// Asserts that the scenarios still reach every path they are there to
/// compare.
pub(crate) fn assert_coverage(coverage: &Coverage) {
    assert_frame_coverage(coverage);
    assert_mode_a_coverage(coverage);
    assert_message_coverage(coverage);
    assert_position_coverage(coverage);
    assert_velocity_coverage(coverage);
    assert_status_coverage(coverage);
}

/// The frame-level decode.
fn assert_frame_coverage(coverage: &Coverage) {
    coverage.reached_all("result ", ["0", "-1", "-2"], 200);
    coverage.reached_all(
        "msgtype=",
        ["0", "4", "5", "11", "16", "17", "18", "20", "21"],
        40,
    );
    coverage.reached_all(
        "msgtype=",
        ["24", "25", "26", "27", "28", "29", "30", "31"],
        1,
    );
    // The structured extended squitters are DF17 and DF18; a first byte built
    // with the wrong format (0x80 is DF16) leaves DF16 with the long
    // address-parity frames alone, and DF17 without the structured ones.
    coverage.reached("msgtype=17", 400_000);
    coverage.reached("msgtype=18", 100_000);
    coverage.reached("msgtype=16", 5000);
    assert!(
        coverage.count("msgtype=17") > 20 * coverage.count("msgtype=16"),
        "DF16 frames ({}) are not under a twentieth of DF17 frames ({}): a structured \
         squitter is being built as DF16",
        coverage.count("msgtype=16"),
        coverage.count("msgtype=17"),
    );
    coverage.reached("correctedbits=1", 100);
    coverage.reached("correctedbits=2", 5);
    coverage.reached("garbage=1", 40);
    coverage.reached("source=4", 20); // SOURCE_MLAT
    coverage.reached("source=3", 20); // SOURCE_SBS
    coverage.reached("source=7", 100); // SOURCE_MODE_S_CHECKED
    coverage.reached("source=11", 20); // SOURCE_ADSB
    coverage.reached("acas_ra_valid=1", 5);
    coverage.reached_all(
        "commb_format=",
        ["1", "2", "3", "4", "5", "6", "7", "8", "9", "10"],
        5,
    );
}

/// Mode A/C: every code, so every spi/squawk/altitude outcome.
fn assert_mode_a_coverage(coverage: &Coverage) {
    coverage.reached("modeac", 65536);
    coverage.reached("msgtype=77", 65536);
    coverage.reached("source=2", 65536); // SOURCE_MODE_AC
    coverage.reached("addrtype=12", 65536); // ADDR_MODE_A
    coverage.reached("spi=1", 1000);
    coverage.reached("baro_alt_valid=1", 1000);
}

/// Every ME type code, the address types and sources DF18 sets, and
/// identification.
fn assert_message_coverage(coverage: &Coverage) {
    for metype in 0..32 {
        coverage.reached(&format!("metype={metype}"), 20);
    }
    coverage.reached_all(
        "addrtype=",
        ["1", "2", "3", "6", "8", "9", "10", "11", "13"],
        20,
    );
    coverage.reached_all("source=", ["8", "9", "10"], 20); // TISB, ADSR, NT
    coverage.reached_all("category=", ["160", "167", "176", "192", "208"], 5);
    coverage.reached("callsign_valid=1", 1000);
    coverage.reached("category_valid=1", 1000);
}

/// Surface and airborne positions.
fn assert_position_coverage(coverage: &Coverage) {
    coverage.reached("cpr_type=1", 500);
    coverage.reached("cpr_type=2", 5000);
    coverage.reached("cpr_odd=1", 1000);
    coverage.reached("gs_valid=1", 5000);
    coverage.reached("airground=1", 500);
    coverage.reached("baro_alt_valid=1", 5000);
    coverage.reached("geom_alt_valid=1", 2000);
    coverage.reached("alt_q_bit=1", 2000);
    coverage.reached("alert=1", 100);
    coverage.reached("accuracy.nic_b_valid=1", 1000);
    assert!(
        coverage.cpr_filtered_total >= 100,
        "the CPR filter counted only {}",
        coverage.cpr_filtered_total
    );
}

/// Airborne velocity.
fn assert_velocity_coverage(coverage: &Coverage) {
    coverage.reached_all("heading_type=", ["1", "4", "5"], 500);
    for flag in [
        "heading_valid",
        "baro_rate_valid",
        "geom_rate_valid",
        "geom_delta_valid",
        "ias_valid",
        "tas_valid",
        "accuracy.nac_v_valid",
    ] {
        coverage.reached(&format!("{flag}=1"), 1000);
    }
    coverage.reached_all("mesub=", ["1", "2", "3", "4"], 500);
}

/// The test message, aircraft status, target state, and operational
/// status.
fn assert_status_coverage(coverage: &Coverage) {
    coverage.reached("squawk_valid=1", 10_000);
    coverage.reached("emergency_valid=1", 1000);
    coverage.reached_all("emergency=", ["0", "1", "2", "3", "4", "5", "6", "7"], 20);
    coverage.reached_all("nav.altitude_source=", ["2", "3", "4"], 50);
    for flag in [
        "nav.modes_valid",
        "nav.qnh_valid",
        "nav.heading_valid",
        "nav.mcp_altitude_valid",
        "nav.fms_altitude_valid",
        "accuracy.nac_p_valid",
        "accuracy.nic_baro_valid",
        "accuracy.gva_valid",
        "accuracy.sda_valid",
        "accuracy.nic_a_valid",
        "accuracy.nic_c_valid",
        "opstatus.valid",
        "opstatus.cc_lw_valid",
    ] {
        coverage.reached(&format!("{flag}=1"), 100);
    }
    coverage.reached_all("nav.modes=", ["1", "2", "4", "8", "16", "32"], 5);
    coverage.reached_all(
        "opstatus.version=",
        ["0", "1", "2", "3", "4", "5", "6", "7"],
        20,
    );
    coverage.reached_all("accuracy.sil_type=", ["1", "2", "3"], 50);
    coverage.reached_all("opstatus.hrd=", ["2", "3"], 50);
    coverage.reached_all("opstatus.tah=", ["1", "2", "3"], 20);
    coverage.reached_all("opstatus.cc_tc=", ["0", "1", "2", "3"], 20);
}
