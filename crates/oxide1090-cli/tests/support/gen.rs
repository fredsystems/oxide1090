// Copyright (C) 2026 Fred Clausen
// SPDX-License-Identifier: GPL-3.0-or-later

//! A deterministic generator of command-line argument lists, for `corpus.rs`.
//!
//! [`corpus`] returns 5,000 lists (`argv[0]` first): 4,000 for the `readsb` personality and 1,000
//! for `viewadsb`. Every list is a function of the fixed seeds below and of the fixture paths, so
//! the same lists are produced on every run.
//!
//! Each list has one to eight items drawn from the rows of the personality's option table (hidden
//! rows included), written as:
//!
//! - the exact name, a prefix that resolves to the row, or (5 %) a prefix that is ambiguous;
//! - `--name=value` or `--name value`, with the value taken from a grammar chosen from the row's
//!   argument placeholder (see [`Kind`]) and corrupted at a per-list rate (none, 5 % or 30 %);
//! - for no-argument rows, occasionally (3 %) a stray `=x`.
//!
//! On top of that, a list may repeat an option (10 %), carry `--net` (40 % of `readsb` lists, so
//! that many lists get past the no-input check), a `--device-type` block with device-specific
//! options in either order (8 %), a positional argument (3 %), a bare `--` (2 %), or one of
//! `--help`, `--usage`, `--version`, `-V`, `-?` and their abbreviations (2 %; half the time
//! alone, where readsb recognises them).
//!
//! Never generated, because the reference cannot be driven with them:
//!
//! - `--snip`, which reads stdin;
//! - `--write-json-globe-index`, after which the reference segfaults on any failure (a recorded
//!   gap, tested in the binary's differential tests).
//!
//! The generator resolves every spelling it produces against the table the way `getopt_long`
//! does (exact match first, then a unique prefix), so a prefix of either excluded option is
//! rejected whatever the length.
//!
//! This file is included by the test binary that uses it with `#[path]`.

use oxide1090_cli::{OptionRow, Personality, READSB_OPTIONS, VIEWADSB_OPTIONS};

/// The seed of the `readsb` lists.
const READSB_SEED: u64 = 0x0123_4567_89ab_cdef;

/// The seed of the `viewadsb` lists.
const VIEWADSB_SEED: u64 = 0xfedc_ba98_7654_3210;

/// How many `readsb` lists [`corpus`] returns.
pub(crate) const READSB_LISTS: usize = 4_000;

/// How many `viewadsb` lists [`corpus`] returns.
pub(crate) const VIEWADSB_LISTS: usize = 1_000;

/// The options never generated, under any spelling.
const EXCLUDED: &[&str] = &["snip", "write-json-globe-index"];

/// The device-specific options that must follow `--device-type`.
const DEVICE_OPTIONS: &[&str] = &[
    "beast-serial",
    "beast-df1117-on",
    "beast-mlat-off",
    "beast-crc-off",
    "beast-df045-on",
    "beast-fec-off",
    "beast-modeac",
    "beast-baudrate",
    "ifile",
    "iformat",
    "throttle",
];

const OUT_OF_RANGE: &[&str] = &[
    "91",
    "-91",
    "181",
    "-181",
    "360",
    "1000",
    "99999",
    "-99999",
    "4294967295",
    "4294967296",
    "-4294967296",
    "2147483647",
    "2147483648",
    "-2147483649",
    "9223372036854775807",
    "9223372036854775808",
    "18446744073709551616",
    "1e30",
    "-1e30",
    "1e308",
    "1e400",
];

const NOT_A_NUMBER: &[&str] = &[
    "nan", "-nan", "NaN", "inf", "-inf", "Infinity", "infinity", "-INF",
];

const HEX_NUMBERS: &[&str] = &[
    "0x0",
    "0x10",
    "0xff",
    "0XFF",
    "0x7fffffff",
    "0x1p3",
    "-0x10",
    "0x",
];

const SUFFIXES: &[&str] = &[
    "x", "abc", "e", "e+", "k", " ", "  5", ".", "..", "_1", "f", "L", "%",
];

const GOOD_NUMBERS: &[&str] = &["0", "1", "10", "60", "300", "1000", "65535"];

const IP_ADDRESSES: &[&str] = &[
    "127.0.0.1",
    "1.2.3.4",
    "0.0.0.0",
    "::1",
    "localhost",
    "example.com",
    "255.255.255.255",
];

const BAD_ADDRESSES: &[&str] = &["", "256.1.1.1", "bogus", " ", "a b", "1.2.3", "::g"];

const GOOD_PORTS: &[&str] = &["1", "80", "30005", "30104", "65535", "65536"];

const BAD_PORTS: &[&str] = &["", "0", "-1", "abc", "30005x", "99999999999", " 5", "0x10"];

const PROTOCOLS: &[&str] = &[
    "beast_out",
    "beast_reduce_out",
    "beast_reduce_plus_out",
    "beast_in",
    "raw_out",
    "raw_in",
    "vrs_out",
    "sbs_in",
    "sbs_in_mlat",
    "sbs_in_jaero",
    "sbs_in_prio",
    "sbs_out",
    "sbs_out_replay",
    "sbs_out_mlat",
    "sbs_out_jaero",
    "sbs_out_prio",
    "asterix_out",
    "asterix_in",
    "json_out",
    "feedmap_out",
    "gpsd_in",
    "uat_in",
    "planefinder_in",
];

const BAD_PROTOCOLS: &[&str] = &[
    "",
    "bogus",
    "BEAST_IN",
    "beast_in ",
    "uat_replay_out",
    "beast",
    "sbs_out_x",
];

const CONNECTOR_EXTRAS: &[&str] = &[
    "silent_fail",
    "uuid=abcd",
    "uuid=",
    "uuid=0123456789abcdef",
    "b,2",
    "extra",
    "",
];

const DEBUG_LETTERS: &str = "AbvnNPRSGtTKOUaCspcgumrXYd7Dy";

const DEBUG_UNKNOWN: &[&str] = &["z", "Q", "1", "?", "_", " ", "\u{e9}", "\u{1f600}"];

const DEVEL_FLAGS: &[&str] = &[
    "legacy_history",
    "readProxy",
    "beast_forward_noforward",
    "beast_set_noforward_timestamp",
    "ifile_no_synthetic",
    "sbs_extra_fields",
    "json_age_fields",
    "beast_dated_dirs",
    "accept_synthetic",
    "ignore_synthetic",
    "dump_reduce",
    "incrementId",
    "debugPlanefinder",
    "debugFlush",
    "omitGlobeFiles",
    "disableAcasCsv",
    "disableAcasJson",
    "enableClientsJson",
    "tar1090NoGlobe",
    "provokeSegfault",
    "debugGPS",
    "debugSerial",
    "debugZstd",
    "disableZstd",
];

const DEVEL_VALUED: &[&str] = &[
    "ping_reject",
    "log_usb_jitter",
    "traceLast",
    "beforeLandHighRes",
    "afterGroundTransitionHighRes",
    "ingestLimitRate",
    "ingestLimitPositionRate",
    "sbs_override_squawk",
    "messageRateMult",
    "mlatForceInterval",
    "mlatForceDistance",
    "forwardMinMessages",
    "lastStatus",
    "apiThreads",
    "log_ppm",
    "LASTSTATUS",
    "Log_PPM",
];

const DEVEL_UNKNOWN: &[&str] = &["", "bogus", "lastStat", "ping_reject ", "mlat"];

const GOOD_DEVICE_TYPES: &[&str] = &[
    "none",
    "ifile",
    "modesbeast",
    "gnshulc",
    "ModesBeast",
    "NONE",
];

const BAD_DEVICE_TYPES: &[&str] = &[
    "rtlsdr", "bladerf", "hackrf", "soapy", "sdrplay", "plutosdr", "airspy", "", "x", "ifil",
    "none ",
];

const GOOD_IFORMATS: &[&str] = &["UC8", "SC16", "SC16Q11", "uc8", "sc16", "Sc16q11"];

const BAD_IFORMATS: &[&str] = &["bogus", "", "SC16Q", "UC16", "SC8", "sc16q11 "];

const GOOD_SERIALS: &[&str] = &["/dev/ttyUSB0", "/dev/ttyS1", "/dev/null", "/dev/ttyACM0"];

const BAD_SERIALS: &[&str] = &["", "relative", "/nonexistent/tty", "/"];

const GOOD_GAINS: &[&str] = &["auto", "auto-verbose", "0", "0.0", "49.6", "58", "AUTO"];

const BAD_GAINS: &[&str] = &["-10", "abc", "", "1e3", "nan", "auto ", "100"];

const GOOD_FILTER_DFS: &[&str] = &[
    "0", "4", "5", "11", "17", "20", "21", "31", "11,17", "0,4,5",
];

const BAD_FILTER_DFS: &[&str] = &["-1", "32", "33", "63", "64", "abc", "", "1,,2", ",", "17x"];

const GOOD_UUIDS: &[&str] = &[
    "0123456789abcdef",
    "01234567-89ab-cdef-0123-456789abcdef",
    "0123456789abcdef0123456789abcdef",
    "aaaaaaaa-bbbb-cccc-dddd-eeeeeeeeeeee",
];

const BAD_UUIDS: &[&str] = &[
    "",
    "xyz",
    "0123456789abcdefg",
    "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef",
    "01234567-89ab-cdef-0123-456789abcdeg",
    " 0123456789abcdef",
];

const GOOD_BIND_ADDRESSES: &[&str] = &[
    "0.0.0.0",
    "127.0.0.1",
    "::",
    "::1",
    "0.0.0.0,::",
    "192.168.1.1,10.0.0.1",
];

const BAD_BIND_ADDRESSES: &[&str] = &["localhost", "bogus", "", "256.1.1.1", ","];

const GOOD_LISTS: &[&str] = &[
    "1,2,3",
    "A1,B2",
    "1",
    "a",
    "10,11,12,13,14,15,16,17,18,19,20",
    "0xA1,0xB2",
];

const BAD_LISTS: &[&str] = &["", "1,,2", ",", "aircraft", " ", "1,2,"];

const POSITIONALS: &[&str] = &[
    "stray", "-", "", "-x", "-lat", "file.txt", "--lat", "--bogus", "--=", "--=x",
];

const HELP_FORMS: &[&str] = &[
    "--help",
    "--usage",
    "--version",
    "-V",
    "-?",
    "--he",
    "--us",
    "--ver",
    "--v",
];

const GOOD_PATH_NAMES: &[&str] = &["a", "out", "x y", "deep/er/path", "dir/", "..", "."];

const BAD_PATHS: &[&str] = &[
    "",
    "/nonexistent/dir/file",
    "relative",
    "/dev/null",
    "/",
    "/tmp",
];

const BAD_HEX: &[&str] = &[
    "", "xyz", "0x", "gggggg", "1234567", "12 34", "-1", "a,b,", ",a",
];

/// The fixture files `--uuid-file` and the path options may name, created by the test.
#[derive(Debug)]
pub(crate) struct Fixtures {
    /// The directory every generated path is placed in.
    pub(crate) dir: String,
    /// Existing files of varying sizes, for `--uuid-file`.
    pub(crate) uuid_files: Vec<String>,
}

/// Which grammar a value comes from, guessed from the row's argument placeholder.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Lat,
    Lon,
    Number,
    Hex,
    ReceiverId,
    Ports,
    Path,
    UuidFile,
    SerialPath,
    DeviceType,
    IFormat,
    FilterDf,
    Connector,
    Debug,
    Devel,
    Uuid,
    BindAddress,
    List,
    DumpBeast,
    Gain,
}

/// The kind of value `name` takes, given its argument placeholder `arg`.
fn kind_of(name: &str, arg: &str) -> Kind {
    match (name, arg) {
        ("device-type", _) => Kind::DeviceType,
        ("iformat", _) => Kind::IFormat,
        ("filter-DF", _) => Kind::FilterDf,
        ("uuid-file", _) => Kind::UuidFile,
        ("beast-serial", _) => Kind::SerialPath,
        ("gain", _) => Kind::Gain,
        ("dump-beast", _) => Kind::DumpBeast,
        (_, "<lat>") => Kind::Lat,
        (_, "<lon>") => Kind::Lon,
        (_, "<addr>" | "<hex>") => Kind::Hex,
        (_, "<receiverId>") => Kind::ReceiverId,
        (_, "<ports>" | "<port>") => Kind::Ports,
        (_, "<dir>" | "<file>" | "<path>" | "<file.csv.gz>") => Kind::Path,
        (_, "<IP,PORT,PROTOCOL>" | "<IP,PORT,protocol>") => Kind::Connector,
        (_, "<flags>") => Kind::Debug,
        (_, "<mode>") => Kind::Devel,
        (_, "<UUID>") => Kind::Uuid,
        (_, "<ip>") => Kind::BindAddress,
        (_, "<list>") => Kind::List,
        _ => Kind::Number,
    }
}

/// xorshift64, with the output scrambled by a multiplication.
#[derive(Debug)]
struct Rng(u64);

impl Rng {
    const fn new(seed: u64) -> Self {
        Self(seed)
    }

    const fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x.wrapping_mul(0x2545_f491_4f6c_dd1d)
    }

    /// A value in `0..n` (`0` when `n` is `0`).
    fn below(&mut self, n: usize) -> usize {
        let Ok(n) = u64::try_from(n) else {
            return 0;
        };
        if n == 0 {
            return 0;
        }
        usize::try_from((self.next() >> 11) % n).unwrap_or(0)
    }

    /// A value in `low..=high`.
    fn range(&mut self, low: usize, high: usize) -> usize {
        low.saturating_add(self.below(high.saturating_sub(low).saturating_add(1)))
    }

    /// `true` with probability `percent` / 100.
    fn percent(&mut self, percent: usize) -> bool {
        self.below(100) < percent
    }

    fn pick(&mut self, items: &[&str]) -> String {
        items
            .get(self.below(items.len()))
            .map_or_else(String::new, |item| (*item).to_owned())
    }
}

/// One table row the generator may spell.
#[derive(Debug, Clone)]
struct Row {
    name: &'static str,
    arg: Option<&'static str>,
}

/// What a spelling of an option resolves to.
enum Resolution<'a> {
    Row(&'a Row),
    Ambiguous,
}

/// One option as written on the command line, and the row it came from.
#[derive(Debug, Clone)]
struct Item {
    args: Vec<String>,
    row: Option<usize>,
}

struct Generator<'a> {
    rng: Rng,
    rows: Vec<Row>,
    eligible: Vec<usize>,
    fixtures: &'a Fixtures,
    viewadsb: bool,
}

/// The 5,000 argument lists: [`READSB_LISTS`] for `readsb`, then [`VIEWADSB_LISTS`] for
/// `viewadsb`.
pub(crate) fn corpus(fixtures: &Fixtures) -> Vec<Vec<String>> {
    let mut lists = Vec::with_capacity(READSB_LISTS.saturating_add(VIEWADSB_LISTS));
    let mut readsb = Generator::new(Personality::Readsb, READSB_SEED, fixtures);
    for index in 0..READSB_LISTS {
        let argv0 = if index % 2 == 0 {
            "readsb"
        } else {
            "/usr/local/bin/oxide1090"
        };
        lists.push(readsb.list(argv0));
    }
    let mut viewadsb = Generator::new(Personality::Viewadsb, VIEWADSB_SEED, fixtures);
    for index in 0..VIEWADSB_LISTS {
        let argv0 = if index % 2 == 0 {
            "viewadsb"
        } else {
            "/usr/bin/oxide1090-viewadsb"
        };
        lists.push(viewadsb.list(argv0));
    }
    lists
}

impl<'a> Generator<'a> {
    fn new(personality: Personality, seed: u64, fixtures: &'a Fixtures) -> Self {
        let table: &[OptionRow] = match personality {
            Personality::Readsb => READSB_OPTIONS,
            Personality::Viewadsb => VIEWADSB_OPTIONS,
        };
        let rows: Vec<Row> = table
            .iter()
            .filter_map(|row| row.name.map(|name| Row { name, arg: row.arg }))
            .collect();
        let eligible = rows
            .iter()
            .enumerate()
            .filter(|(_, row)| !EXCLUDED.contains(&row.name))
            .map(|(index, _)| index)
            .collect();
        Self {
            rng: Rng::new(seed),
            rows,
            eligible,
            fixtures,
            viewadsb: personality == Personality::Viewadsb,
        }
    }

    /// What `getopt_long` makes of `--prefix`: an exact name first, else the one name it begins.
    fn resolve(&self, prefix: &str) -> Resolution<'_> {
        if let Some(row) = self.rows.iter().find(|row| row.name == prefix) {
            return Resolution::Row(row);
        }
        let mut matches = self.rows.iter().filter(|row| row.name.starts_with(prefix));
        match matches.next() {
            Some(first) if !matches.any(|row| row.name != first.name) => Resolution::Row(first),
            _ => Resolution::Ambiguous,
        }
    }

    /// The shortest prefix length of `name` that resolves to a row named `name`.
    fn unique_length(&self, name: &str) -> usize {
        (1..=name.len())
            .find(|&length| {
                name.get(..length).is_some_and(|prefix| {
                    matches!(self.resolve(prefix), Resolution::Row(row) if row.name == name)
                })
            })
            .unwrap_or(name.len())
    }

    /// A spelling of `row`: exact (70 %), a resolving prefix (25 %), or an ambiguous one (5 %).
    fn spell(&mut self, name: &str) -> String {
        let unique = self.unique_length(name);
        let roll = self.rng.below(100);
        let length = if roll < 5 && unique > 1 {
            self.rng.range(1, unique.saturating_sub(1))
        } else if roll < 30 && unique < name.len() {
            self.rng.range(unique, name.len().saturating_sub(1))
        } else {
            name.len()
        };
        name.get(..length).unwrap_or(name).to_owned()
    }

    /// A value of `kind`, corrupted with probability `corrupt` / 100.
    fn value(&mut self, kind: Kind, corrupt: usize) -> String {
        match kind {
            Kind::Lat => {
                let valid = self.decimal(90);
                self.maybe_corrupt(corrupt, valid)
            }
            Kind::Lon => {
                let valid = self.decimal(180);
                self.maybe_corrupt(corrupt, valid)
            }
            Kind::Number => {
                let valid = self.number();
                self.maybe_corrupt(corrupt, valid)
            }
            Kind::Hex => {
                let valid = self.hex_address();
                self.choose(corrupt, &[valid.as_str()], BAD_HEX)
            }
            Kind::ReceiverId => {
                let digits = self.rng.range(1, 20);
                let valid = self.hex_digits(digits);
                let sixteen = self.hex_digits(16);
                self.choose(corrupt, &[sixteen.as_str(), valid.as_str()], BAD_HEX)
            }
            Kind::Ports => self.ports(corrupt),
            Kind::Path => self.path(corrupt),
            Kind::UuidFile => self.uuid_file(corrupt),
            Kind::SerialPath => self.choose(corrupt, GOOD_SERIALS, BAD_SERIALS),
            Kind::DeviceType => self.choose(corrupt, GOOD_DEVICE_TYPES, BAD_DEVICE_TYPES),
            Kind::IFormat => self.choose(corrupt, GOOD_IFORMATS, BAD_IFORMATS),
            Kind::FilterDf => self.choose(corrupt, GOOD_FILTER_DFS, BAD_FILTER_DFS),
            Kind::Connector => self.connector(corrupt),
            Kind::Debug => self.debug_letters(corrupt),
            Kind::Devel => self.devel(corrupt),
            Kind::Uuid => self.choose(corrupt, GOOD_UUIDS, BAD_UUIDS),
            Kind::BindAddress => self.choose(corrupt, GOOD_BIND_ADDRESSES, BAD_BIND_ADDRESSES),
            Kind::List => self.choose(corrupt, GOOD_LISTS, BAD_LISTS),
            Kind::DumpBeast => self.dump_beast(corrupt),
            Kind::Gain => self.choose(corrupt, GOOD_GAINS, BAD_GAINS),
        }
    }

    fn choose(&mut self, corrupt: usize, good: &[&str], bad: &[&str]) -> String {
        if self.rng.percent(corrupt) {
            self.rng.pick(bad)
        } else {
            self.rng.pick(good)
        }
    }

    fn maybe_corrupt(&mut self, corrupt: usize, valid: String) -> String {
        if !self.rng.percent(corrupt) {
            return valid;
        }
        match self.rng.below(7) {
            0 => self.rng.pick(OUT_OF_RANGE),
            1 => self.rng.pick(NOT_A_NUMBER),
            2 => self.rng.pick(HEX_NUMBERS),
            3 => String::new(),
            4 => format!("{valid}{}", self.rng.pick(SUFFIXES)),
            5 => format!("-{valid}"),
            _ => format!("+{valid}"),
        }
    }

    /// A decimal below `limit`, as `[-]int.frac` or `[-]int`.
    fn decimal(&mut self, limit: usize) -> String {
        let sign = if self.rng.percent(40) { "-" } else { "" };
        let whole = self.rng.below(limit.saturating_add(1));
        match self.rng.below(6) {
            0 => format!("{sign}{whole}"),
            1 => format!("{sign}{limit}"),
            2 => "0".to_owned(),
            _ => {
                let fraction = self.rng.below(1_000_000);
                format!("{sign}{whole}.{fraction:06}")
            }
        }
    }

    fn number(&mut self) -> String {
        match self.rng.below(7) {
            0..=2 => self.rng.below(100).to_string(),
            3 => self.rng.below(100_000).to_string(),
            4 => {
                let whole = self.rng.below(1000);
                let fraction = self.rng.below(1000);
                format!("{whole}.{fraction}")
            }
            5 => format!("{}e{}", self.rng.below(10), self.rng.below(5)),
            _ => self.rng.pick(GOOD_NUMBERS),
        }
    }

    fn hex_digits(&mut self, count: usize) -> String {
        let mut text = String::new();
        for _ in 0..count {
            let digit = self.rng.below(16);
            let letter = if self.rng.percent(30) {
                format!("{digit:X}")
            } else {
                format!("{digit:x}")
            };
            text.push_str(&letter);
        }
        text
    }

    fn hex_address(&mut self) -> String {
        match self.rng.below(5) {
            0 => {
                let digits = self.rng.range(1, 8);
                self.hex_digits(digits)
            }
            1 => format!("0x{}", self.hex_digits(6)),
            _ => self.hex_digits(6),
        }
    }

    fn ports(&mut self, corrupt: usize) -> String {
        if self.rng.percent(corrupt) {
            return match self.rng.below(4) {
                0 => self.rng.pick(BAD_PORTS),
                1 => "1,,2".to_owned(),
                2 => (30_000..30_040)
                    .map(|port: u32| port.to_string())
                    .collect::<Vec<_>>()
                    .join(","),
                _ => ",".to_owned(),
            };
        }
        let count = self.rng.range(1, 4);
        let ports: Vec<String> = (0..count).map(|_| self.rng.pick(GOOD_PORTS)).collect();
        ports.join(",")
    }

    fn path(&mut self, corrupt: usize) -> String {
        if self.rng.percent(corrupt) {
            return match self.rng.below(8) {
                0 => "a".repeat(300),
                1 => format!("{}/x y/{}", self.fixtures.dir, "b".repeat(100)),
                _ => self.rng.pick(BAD_PATHS),
            };
        }
        format!("{}/{}", self.fixtures.dir, self.rng.pick(GOOD_PATH_NAMES))
    }

    fn uuid_file(&mut self, corrupt: usize) -> String {
        if self.rng.percent(corrupt) {
            return match self.rng.below(4) {
                0 => format!("{}/missing", self.fixtures.dir),
                1 => self.fixtures.dir.clone(),
                2 => String::new(),
                _ => "/dev/null".to_owned(),
            };
        }
        let index = self.rng.below(self.fixtures.uuid_files.len());
        self.fixtures
            .uuid_files
            .get(index)
            .cloned()
            .unwrap_or_default()
    }

    fn connector(&mut self, corrupt: usize) -> String {
        let bad = self.rng.percent(corrupt);
        let mut tokens: Vec<String> = vec![
            self.connector_part(bad, IP_ADDRESSES, BAD_ADDRESSES),
            self.connector_part(bad, GOOD_PORTS, BAD_PORTS),
            self.connector_part(bad, PROTOCOLS, BAD_PROTOCOLS),
        ];
        if bad {
            match self.rng.below(5) {
                0 => tokens.truncate(2),
                1 => tokens.truncate(1),
                2 => tokens.clear(),
                3 => {
                    let at = self.rng.range(0, tokens.len());
                    tokens.insert(at, self.rng.pick(CONNECTOR_EXTRAS));
                }
                _ => tokens.push(self.rng.pick(CONNECTOR_EXTRAS)),
            }
        } else {
            match self.rng.below(10) {
                0 => tokens.push(self.rng.pick(CONNECTOR_EXTRAS)),
                1 => tokens.insert(0, "silent_fail".to_owned()),
                _ => {}
            }
        }
        tokens.join(",")
    }

    /// One part of a connector: from `good`, or (when `bad` and 40 % of the time) from `broken`.
    fn connector_part(&mut self, bad: bool, good: &[&str], broken: &[&str]) -> String {
        if bad && self.rng.percent(40) {
            self.rng.pick(broken)
        } else {
            self.rng.pick(good)
        }
    }

    fn debug_letters(&mut self, corrupt: usize) -> String {
        let count = self.rng.below(5);
        let mut text = String::new();
        for _ in 0..count {
            if self.rng.percent(corrupt) {
                text.push_str(&self.rng.pick(DEBUG_UNKNOWN));
            } else {
                let at = self.rng.below(DEBUG_LETTERS.len());
                text.push_str(DEBUG_LETTERS.get(at..=at).unwrap_or("v"));
            }
        }
        if self.rng.percent(5) {
            DEBUG_LETTERS.clone_into(&mut text);
        }
        text
    }

    fn devel(&mut self, corrupt: usize) -> String {
        if self.rng.percent(corrupt) {
            let keyword = self.rng.pick(DEVEL_UNKNOWN);
            return if self.rng.percent(50) {
                format!("{keyword},{}", self.number())
            } else {
                keyword
            };
        }
        if self.rng.percent(35) {
            return self.rng.pick(DEVEL_FLAGS);
        }
        let keyword = self.rng.pick(DEVEL_VALUED);
        match self.rng.below(5) {
            0 => keyword,
            1 => format!("{keyword},"),
            _ => {
                let number = self.number();
                let value = self.maybe_corrupt(corrupt, number);
                format!("{keyword},{value}")
            }
        }
    }

    fn dump_beast(&mut self, corrupt: usize) -> String {
        let dir = self.path(corrupt);
        match self.rng.below(4) {
            0 => dir,
            1 => format!("{dir},{}", self.number()),
            _ => {
                let interval = self.number();
                let level = self.rng.below(25).to_string();
                let level = self.maybe_corrupt(corrupt, level);
                format!("{dir},{interval},{level}")
            }
        }
    }

    /// The argument vector elements for one option of `row`, spelled as `spelling`.
    fn item(&mut self, row: usize, corrupt: usize) -> Option<Item> {
        let name = self.rows.get(row)?.name;
        let spelling = self.spell(name);
        let resolved = match self.resolve(&spelling) {
            Resolution::Row(resolved) => Some(resolved.clone()),
            Resolution::Ambiguous => None,
        };
        if let Some(resolved) = &resolved
            && EXCLUDED.contains(&resolved.name)
        {
            return None;
        }
        let flag = format!("--{spelling}");
        let kind = resolved
            .as_ref()
            .and_then(|resolved| resolved.arg.map(|arg| kind_of(resolved.name, arg)));
        let args = if let Some(kind) = kind {
            if self.rng.percent(3) {
                vec![flag]
            } else {
                let value = self.value(kind, corrupt);
                if self.rng.percent(50) {
                    vec![format!("{flag}={value}")]
                } else {
                    vec![flag, value]
                }
            }
        } else if resolved.is_none() && self.rng.percent(20) {
            let value = self.number();
            vec![format!("{flag}={value}")]
        } else if resolved.is_some() && self.rng.percent(3) {
            let junk = self.rng.pick(&["x", "1", "", "a b"]);
            vec![format!("{flag}={junk}")]
        } else {
            vec![flag]
        };
        Some(Item {
            args,
            row: resolved.is_some().then_some(row),
        })
    }

    fn random_item(&mut self, corrupt: usize) -> Item {
        loop {
            let pick = self.rng.below(self.eligible.len());
            if let Some(row) = self.eligible.get(pick).copied()
                && let Some(item) = self.item(row, corrupt)
            {
                return item;
            }
        }
    }

    fn row_named(&self, name: &str) -> Option<usize> {
        self.rows.iter().position(|row| row.name == name)
    }

    /// `--device-type` and one or two device-specific options, in either order.
    fn device_block(&mut self, corrupt: usize) -> Vec<Item> {
        let mut items = Vec::new();
        let Some(device_type) = self.row_named("device-type") else {
            return items;
        };
        let wanted = self.rng.range(1, 2);
        let mut options = Vec::new();
        for _ in 0..wanted {
            let name = self.rng.pick(DEVICE_OPTIONS);
            if let Some(row) = self.row_named(&name)
                && let Some(item) = self.exact_item(row, corrupt)
            {
                options.push(item);
            }
        }
        let value = if self.rng.percent(80) {
            self.rng.pick(GOOD_DEVICE_TYPES)
        } else {
            self.rng.pick(BAD_DEVICE_TYPES)
        };
        let type_item = Item {
            args: vec![format!("--device-type={value}")],
            row: Some(device_type),
        };
        if self.rng.percent(60) {
            items.push(type_item);
            items.extend(options);
        } else {
            items.extend(options);
            items.push(type_item);
        }
        items
    }

    /// An item for `row` spelled with its full name.
    fn exact_item(&mut self, row: usize, corrupt: usize) -> Option<Item> {
        let resolved = self.rows.get(row)?.clone();
        let flag = format!("--{}", resolved.name);
        let args = match resolved.arg {
            Some(arg) => {
                let value = self.value(kind_of(resolved.name, arg), corrupt);
                vec![format!("{flag}={value}")]
            }
            None => vec![flag],
        };
        Some(Item {
            args,
            row: Some(row),
        })
    }

    fn insert(&mut self, items: &mut Vec<Item>, item: Item) {
        let at = self.rng.range(0, items.len());
        items.insert(at, item);
    }

    fn plain(text: &str) -> Item {
        Item {
            args: vec![text.to_owned()],
            row: None,
        }
    }

    /// One argument list, `argv[0]` first.
    fn list(&mut self, argv0: &str) -> Vec<String> {
        let corrupt = match self.rng.below(10) {
            0..=3 => 0,
            4..=6 => 5,
            _ => 30,
        };
        let count = self.rng.range(1, 8);
        let mut items: Vec<Item> = (0..count).map(|_| self.random_item(corrupt)).collect();

        if !self.viewadsb && self.rng.percent(40) {
            let net = Self::plain("--net");
            self.insert(&mut items, net);
        }
        if self.rng.percent(8) {
            let at = self.rng.range(0, items.len());
            let block = self.device_block(corrupt);
            items.splice(at..at, block);
        }
        if self.rng.percent(10) {
            self.repeat(&mut items, corrupt);
        }
        if self.rng.percent(3) {
            let text = self.rng.pick(POSITIONALS);
            let item = Self::plain(&text);
            self.insert(&mut items, item);
        }
        if self.rng.percent(2) {
            let item = Self::plain("--");
            self.insert(&mut items, item);
        }
        if self.rng.percent(2) {
            let text = self.rng.pick(HELP_FORMS);
            let item = Self::plain(&text);
            if self.rng.percent(50) {
                items = vec![item];
            } else {
                self.insert(&mut items, item);
            }
        }

        let mut argv = vec![argv0.to_owned()];
        argv.extend(items.into_iter().flat_map(|item| item.args));
        argv
    }

    /// Adds a second copy of one of the options, at or after the original: the same bytes, or the
    /// same row with a fresh value.
    fn repeat(&mut self, items: &mut Vec<Item>, corrupt: usize) {
        let from = self.rng.below(items.len());
        let Some(original) = items.get(from).cloned() else {
            return;
        };
        let copy = match original.row {
            Some(row) if self.rng.percent(50) => self.exact_item(row, corrupt),
            _ => None,
        }
        .unwrap_or(original);
        let at = self.rng.range(from.saturating_add(1), items.len());
        items.insert(at, copy);
    }
}
