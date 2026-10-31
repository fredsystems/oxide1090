// Copyright (C) 2026 Fred Clausen
// SPDX-License-Identifier: GPL-3.0-or-later

//! Parses a sample of zones straight from the host's
//! `/usr/share/zoneinfo` (when present) and checks the result against
//! published, independently-known facts -- not against glibc running in
//! this process, which is out of scope (no `unsafe`, no C). Skipped with
//! a message when `/usr/share/zoneinfo` does not exist, which is the
//! normal case on a NixOS host (zoneinfo lives under `/etc/zoneinfo`
//! instead).

use std::fs;
use std::path::Path;

use oxide1090_tz::TimeZone;

const ZONEINFO_DIR: &str = "/usr/share/zoneinfo";

#[test]
fn system_zoneinfo_sample_matches_published_offsets() {
    if !Path::new(ZONEINFO_DIR).is_dir() {
        eprintln!("skipping: {ZONEINFO_DIR} is not present on this host");
        return;
    }

    // (zone, unix_seconds, expected utc_offset_seconds, expected abbreviation)
    let cases: &[(&str, i64, i32, &str)] = &[
        ("Europe/Berlin", 1_679_792_399, 3_600, "CET"),
        ("Europe/Berlin", 1_679_792_400, 7_200, "CEST"),
        ("America/New_York", 1_678_604_399, -18_000, "EST"),
        ("America/New_York", 1_678_604_400, -14_400, "EDT"),
        ("UTC", 0, 0, "UTC"),
    ];

    for &(zone, instant, expected_offset, expected_abbr) in cases {
        let path = Path::new(ZONEINFO_DIR).join(zone);
        let bytes = fs::read(&path).unwrap_or_else(|err| {
            panic!("reading {path:?} from the system zoneinfo directory: {err}")
        });
        let tz = TimeZone::from_tzif_bytes(&bytes)
            .unwrap_or_else(|err| panic!("parsing {path:?}: {err}"));
        let local = tz.local(instant);
        assert_eq!(local.utc_offset_seconds, expected_offset, "{zone} offset");
        assert_eq!(local.abbreviation, expected_abbr, "{zone} abbreviation");
    }
}
