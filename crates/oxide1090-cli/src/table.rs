// Copyright (C) 2026 Fred Clausen
// SPDX-License-Identifier: GPL-3.0-or-later
//
// Derived from readsb's `help.h` at the parity commit
// a20dff7f031edd18586d47d5995aeb13865e5b87. The notices of the original follow.
//
// Part of readsb, a Mode-S/ADSB/TIS message decoder.
//
// help.h: main program help header
//
// Copyright (c) 2019 Michael Wolf <michael@mictronics.de>
//
// This file is free software: you can redistribute it and/or modify
// it under the terms of the GNU General Public License as published by
// the Free Software Foundation, either version 3 of the License, or
// any later version.
//
// This file is distributed in the hope that it will be useful, but
// WITHOUT ANY WARRANTY; without even the implied warranty of
// MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the GNU
// General Public License for more details.
//
// You should have received a copy of the GNU General Public License
// along with this program.  If not, see <http://www.gnu.org/licenses/>.

//! The option tables, transcribed from `help.h`.
//!
//! One table per personality. Each is the table of the reference binary the
//! flake builds: every `#ifdef ENABLE_*` block (the optional SDR backends)
//! is absent, the interactive options are present, and the
//! `--preamble-threshold` row carries the values `demod_2400.h` gives its
//! macros. The text is verbatim, including its typos, and is not reflowed:
//! `--help` is a byte-exact compatibility surface.
//!
//! A row with no name is a group header (`flags` is [`RowFlags::None`]) or a
//! free-standing doc line ([`RowFlags::Doc`]); both print the same way. The
//! `group` and `key`-value columns of the C rows are not needed: `argp.c`
//! ignores `group`, and [`OptionKey`] replaces the numeric key.

use crate::key::OptionKey;

/// How a table row is treated, mirroring `argp.h`'s `OPTION_*` flags.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RowFlags {
    /// An ordinary row (`0`): an option, or a group header when it has no
    /// name.
    None,
    /// A free-standing documentation line (`OPTION_DOC`); it has no name.
    Doc,
    /// An option accepted on the command line but left out of `--help` and
    /// `--usage` (`OPTION_HIDDEN`).
    Hidden,
}

/// One row of an option table (`struct argp_option`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OptionRow {
    /// The long option name, without the leading `--`. `None` for a group
    /// header or a doc line.
    pub name: Option<&'static str>,
    /// The key `parse_opt` dispatches on. `None` exactly when `name` is
    /// `None`.
    pub key: Option<OptionKey>,
    /// The argument placeholder, for example `<lat>`. `None` when the option
    /// takes no argument.
    pub arg: Option<&'static str>,
    /// How the row is treated.
    pub flags: RowFlags,
    /// The help text, or the header text when `name` is `None`.
    pub doc: Option<&'static str>,
}

impl OptionRow {
    /// Appends `--name` and, when the row takes an argument, `=arg` to `out`,
    /// as `argp.c` formats an option in both `--help` and `--usage`. Appends
    /// nothing for a row without a name.
    pub(crate) fn push_spec(&self, out: &mut Vec<u8>) {
        let Some(name) = self.name else {
            return;
        };
        out.extend_from_slice(b"--");
        out.extend_from_slice(name.as_bytes());
        if let Some(arg) = self.arg {
            out.push(b'=');
            out.extend_from_slice(arg.as_bytes());
        }
    }
}

/// `state.maxlen` of `argp_parse` (`argp.c:87-97`): the longest
/// `name[=arg]` over every named row of `rows`, hidden rows included, plus
/// two. `--help` and `--usage` size their columns from it.
#[must_use]
pub fn argp_maxlen(rows: &[OptionRow]) -> usize {
    let widest = rows
        .iter()
        .filter_map(|row| {
            let name = row.name?;
            let arg = row.arg.map_or(0, |arg| arg.len().saturating_add(1));
            Some(name.len().saturating_add(arg))
        })
        .max()
        .unwrap_or(0);
    widest.saturating_add(2)
}

const fn header(doc: &'static str) -> OptionRow {
    OptionRow {
        name: None,
        key: None,
        arg: None,
        flags: RowFlags::None,
        doc: Some(doc),
    }
}

const fn doc_row(doc: &'static str) -> OptionRow {
    OptionRow {
        name: None,
        key: None,
        arg: None,
        flags: RowFlags::Doc,
        doc: Some(doc),
    }
}

const fn option(
    name: &'static str,
    key: OptionKey,
    arg: Option<&'static str>,
    doc: &'static str,
) -> OptionRow {
    OptionRow {
        name: Some(name),
        key: Some(key),
        arg,
        flags: RowFlags::None,
        doc: Some(doc),
    }
}

const fn hidden(
    name: &'static str,
    key: OptionKey,
    arg: Option<&'static str>,
    doc: &'static str,
) -> OptionRow {
    OptionRow {
        name: Some(name),
        key: Some(key),
        arg,
        flags: RowFlags::Hidden,
        doc: Some(doc),
    }
}

/// The option table of the `readsb` personality (`optionsReadsb`): 136 rows,
/// 129 of them named (`beast-serial` appears twice, once under the Beast
/// options and once under the GNS HULC options).
pub static READSB_OPTIONS: &[OptionRow] = &[
    header("General options:"),
    option(
        "lat",
        OptionKey::Lat,
        Some("<lat>"),
        "Reference/receiver surface latitude",
    ),
    option(
        "lon",
        OptionKey::Lon,
        Some("<lon>"),
        "Reference/receiver surface longitude",
    ),
    option(
        "no-interactive",
        OptionKey::NoInteractive,
        None,
        "Disable interactive mode, print to stdout",
    ),
    option(
        "interactive-ttl",
        OptionKey::InteractiveTTL,
        Some("<sec>"),
        "Remove from list if idle for <sec> (default: 60)",
    ),
    option(
        "modeac",
        OptionKey::ModeAc,
        None,
        "Enable decoding of SSR Modes 3/A & 3/C",
    ),
    option(
        "modeac-auto",
        OptionKey::ModeAcAuto,
        None,
        "Enable Mode A/C if requested by a Beast connection",
    ),
    option(
        "max-range",
        OptionKey::MaxRange,
        Some("<dist>"),
        "Absolute maximum range for position decoding (in nm, default: 300)",
    ),
    option(
        "fix",
        OptionKey::Fix,
        None,
        "Enable CRC single-bit error correction (default)",
    ),
    option(
        "no-fix",
        OptionKey::NoFix,
        None,
        "Disable CRC single-bit error correction",
    ),
    option(
        "no-fix-df",
        OptionKey::NoFixDf,
        None,
        "Disable CRC single-bit error correction on the DF type to produce more DF17 messages (disabling reduces CPU usage)",
    ),
    option("metric", OptionKey::Metric, None, "Use metric units"),
    option(
        "show-only",
        OptionKey::ShowOnly,
        Some("<addr>"),
        "Show only messages by given ICAO on stdout",
    ),
    option(
        "process-only",
        OptionKey::ProcessOnly,
        Some("<addr>"),
        "Process only messages by given ICAO",
    ),
    option(
        "filter-DF",
        OptionKey::FilterDF,
        Some("<type>"),
        "When displaying decoded ModeS messages on stdout only show this DF type",
    ),
    hidden(
        "aggressive",
        OptionKey::Aggressive,
        None,
        "Enable two-bit CRC error correction",
    ),
    option(
        "device-type",
        OptionKey::DeviceType,
        Some("<type>"),
        "Select SDR type (this needs to be placed on the command line before any SDR type specific options)",
    ),
    option(
        "gain",
        OptionKey::Gain,
        Some("<db>"),
        "Set gain (default: auto gain, possible values for rtl-sdr devices: auto auto-verbose 0.0 0.9 1.4 2.7 3.7 7.7 8.7 12.5 14.4 15.7 16.6 19.7 20.7 22.9 25.4 28.0 29.7 32.8 33.8 36.4 37.2 38.6 40.2 42.1 43.4 43.9 44.5 48.0 49.6 58)",
    ),
    option(
        "freq",
        OptionKey::Freq,
        Some("<hz>"),
        "Set frequency (default: 1090 MHz)",
    ),
    option(
        "interactive",
        OptionKey::Interactive,
        None,
        "Interactive mode refreshing data on screen. Implies --throttle",
    ),
    option("raw", OptionKey::Raw, None, "Show only messages hex values"),
    option(
        "preamble-threshold",
        OptionKey::PreambleThreshold,
        Some("<40-400>"),
        "lower threshold --> more CPU usage (default: 58, pi zero / pi 1: 75, hot CPU 42)",
    ),
    option(
        "forward-mlat",
        OptionKey::ForwardMlat,
        None,
        "Forward received beast mlat results to beast output ports",
    ),
    option(
        "forward-mlat-sbs",
        OptionKey::ForwardMlatSbs,
        None,
        "Forward received mlat results to sbs output ports",
    ),
    hidden(
        "mlat",
        OptionKey::Mlat,
        None,
        "Display raw messages in Beast ASCII mode",
    ),
    option(
        "stats",
        OptionKey::Stats,
        None,
        "Print stats at exit. No other output",
    ),
    option(
        "stats-range",
        OptionKey::StatsRange,
        None,
        "Collect/show range histogram",
    ),
    option(
        "stats-every",
        OptionKey::StatsEvery,
        Some("<sec>"),
        "Show and reset stats every <sec> seconds (rounded to the nearest 10 seconds due to implementation, first inteval can be up to 5 seconds shorter)",
    ),
    option(
        "auto-exit",
        OptionKey::AutoExit,
        Some("<sec>"),
        "Run for X seconds, then exit (default: run indefinitely)",
    ),
    option(
        "range-outline-hours",
        OptionKey::RangeOutlineDuration,
        Some("<hours>"),
        "Make the range outline retain data for the last X hours (float, default: 24.0)",
    ),
    option(
        "onlyaddr",
        OptionKey::OnlyAddr,
        None,
        "Show only ICAO addresses",
    ),
    option(
        "gnss",
        OptionKey::Gnss,
        None,
        "Show altitudes as GNSS when available",
    ),
    option(
        "snip",
        OptionKey::Snip,
        Some("<level>"),
        "Strip IQ file removing samples < level",
    ),
    option(
        "debug",
        OptionKey::Debug,
        Some("<flags>"),
        "Debug mode (verbose), n: network, P: CPR, S: speed check",
    ),
    option(
        "devel",
        OptionKey::Devel,
        Some("<mode>"),
        "Development debugging mode, see source for options, can be specified more than once",
    ),
    option(
        "receiver-focus",
        OptionKey::ReceiverFocus,
        Some("<receiverId>"),
        "only process messages from receiverId",
    ),
    option(
        "cpr-focus",
        OptionKey::CprFocus,
        Some("<hex>"),
        "show CPR details for this hex",
    ),
    option(
        "leg-focus",
        OptionKey::LegFocus,
        Some("<hex>"),
        "show leg marking details for this hex",
    ),
    option(
        "trace-focus",
        OptionKey::TraceFocus,
        Some("<hex>"),
        "show traceAdd details for this hex",
    ),
    option("quiet", OptionKey::Quiet, None, "Disable output (default)"),
    hidden(
        "dcfilter",
        OptionKey::DcFilter,
        None,
        "Apply a 1Hz DC filter to input data (requires more CPU)",
    ),
    hidden(
        "enable-biastee",
        OptionKey::BiasTee,
        None,
        "Enable bias tee on supporting interfaces (default: disabled)",
    ),
    option(
        "write-json",
        OptionKey::JsonDir,
        Some("<dir>"),
        "Periodically write json output to <dir>",
    ),
    option(
        "write-prom",
        OptionKey::PromFile,
        Some("<file>"),
        "Periodically write prometheus output to <file>",
    ),
    option(
        "write-globe-history",
        OptionKey::GlobeHistoryDir,
        Some("<dir>"),
        "Write traces to this directory, 1 gz compressed json per day and airframe",
    ),
    option(
        "write-state",
        OptionKey::StateDir,
        Some("<dir>"),
        "Write state to disk to have traces after a restart",
    ),
    option(
        "write-state-every",
        OptionKey::StateInterval,
        Some("<seconds>"),
        "Continuously write state to disk every X seconds (default: 3600)",
    ),
    option(
        "write-state-only-on-exit",
        OptionKey::StateOnlyOnExit,
        None,
        "Don't continously update state.",
    ),
    option(
        "heatmap-dir",
        OptionKey::HeatmapDir,
        Some("<dir>"),
        "Change the directory where heatmaps are saved (default is in globe history dir)",
    ),
    option(
        "heatmap",
        OptionKey::Heatmap,
        Some("<interval in seconds>"),
        "Make Heatmap, each aircraft at most every interval seconds (creates historydir/heatmap.bin and exit after that)",
    ),
    option(
        "dump-beast",
        OptionKey::DumpBeastDir,
        Some("<dir>,<interval>,<compressionLevel>"),
        "Dump compressed beast files to this directory, start a new file evey interval seconds",
    ),
    option(
        "write-json-every",
        OptionKey::JsonTime,
        Some("<sec>"),
        "Write json output and update API json every sec seconds (default 1)",
    ),
    option(
        "json-location-accuracy",
        OptionKey::JsonLocAcc,
        Some("<n>"),
        "Accuracy of receiver location: 0: no location / internal use only, 1: 2 decimals, 2: exact (default), 3: 1 decimals, 4: 0 decimals",
    ),
    option(
        "ac-hash-bits",
        OptionKey::AcHashBits,
        Some("<n>"),
        "Main hash map size: 2^n entries (default: AIRCRAFT_HASH_BITS)",
    ),
    option(
        "max-aircraft",
        OptionKey::MaxAircraft,
        Some("<n>"),
        "Stop creating aircraft for new addresses while this many are tracked (default: 100000, no limit with --net-ingest; 0: no limit)",
    ),
    option(
        "write-json-globe-index",
        OptionKey::JsonGlobeIndex,
        None,
        "Write specially indexed globe_xxxx.json files (for tar1090)",
    ),
    option(
        "write-receiver-id-json",
        OptionKey::NetReceiverIdJson,
        None,
        "Write receivers.json",
    ),
    option(
        "json-trace-interval",
        OptionKey::JsonTraceInt,
        Some("<seconds>"),
        "Interval after which a new position will guaranteed to be written to the trace and the json position output (default: 30)",
    ),
    option(
        "json-trace-hist-only",
        OptionKey::JsonTraceHistOnly,
        Some("1,2,3,8"),
        "Don't write recent(1), full(2), either(3) traces to /run, only archive via write-globe-history (8: irregularly write limited traces to run, subject to change)",
    ),
    option(
        "full-trace-dir",
        OptionKey::FullTraceDir,
        Some("<dir>"),
        "when using globe-index, write full traces to this directory instead of --write-json dir (typically /run/readsb), this can be used to reduce memory usage at the cost of roughly 100 IOPS for global traffic",
    ),
    option(
        "write-json-gzip",
        OptionKey::JsonGzip,
        None,
        "Write aircraft.json also as aircraft.json.gz",
    ),
    option(
        "write-json-binCraft-only",
        OptionKey::JsonOnlyBin,
        Some("<n>"),
        "Use only binary binCraft format for globe files (1), for aircraft.json as well (2)",
    ),
    option(
        "write-binCraft-old",
        OptionKey::EnableBinGz,
        None,
        "write old gzipped binCraft files\n",
    ),
    option(
        "json-reliable",
        OptionKey::JsonReliable,
        Some("<n>"),
        "Minimum position reliability to put it into json (default: 1, globe options will default set this to 2, disable speed filter: -1, max: 4)",
    ),
    option(
        "json-separate-alt-ground",
        OptionKey::JsonSeparateGround,
        Some("<n>"),
        "setting 1: json output: alt_baro always a number. extra ground flag (true or false); setting 0 (default): alt_baro changes to the string ground when aircraft are on the ground",
    ),
    option(
        "position-persistence",
        OptionKey::PositionPersistence,
        Some("<n>"),
        "Position persistence against outliers (default: 4), incremented by json-reliable minus 1",
    ),
    option(
        "jaero-timeout",
        OptionKey::JaeroTimeout,
        Some("<n>"),
        "How long in minutes JAERO positions remain valid and on the map in tar1090 (default:33)",
    ),
    option(
        "db-file",
        OptionKey::DbFile,
        Some("<file.csv.gz>"),
        "Default: \"none\" (as of writing a compatible file is available here: https://github.com/wiedehopf/tar1090-db/tree/csv)",
    ),
    option(
        "db-file-lt",
        OptionKey::DbFileLongtype,
        None,
        "aircraft.json: add long type as field desc, add field ownOp for the owner, add field year",
    ),
    header("Network options:"),
    option(
        "net-connector",
        OptionKey::NetConnector,
        Some("<IP,PORT,PROTOCOL>"),
        "connect as TCP client to listen port / TCP server at IP and PORT, can be specified multiple times (e.g. 127.0.0.1,23004,beast_out) Protocols: beast_out, beast_in, raw_out, raw_in, sbs_in, sbs_in_jaero, sbs_out, sbs_out_jaero, vrs_out, json_out, gpsd_in, uat_in, uat_replay_out, planefinder_in, asterix_in, asterix_out (one failover ip/address,port can be specified: primary-address,primary-port,protocol,failover-address,failover-port) (any position in the comma separated list can also be either silent_fail or uuid=<uuid>)",
    ),
    option("net", OptionKey::Net, None, "Enable networking"),
    option(
        "net-only",
        OptionKey::NetOnly,
        None,
        "Legacy Option, Enable networking, use --net instead",
    ),
    option(
        "net-bind-address",
        OptionKey::NetBindAddr,
        Some("<ip>"),
        "IP address to bind to (default: Any; Use 127.0.0.1 for private)",
    ),
    option(
        "net-bo-port",
        OptionKey::NetBoPorts,
        Some("<ports>"),
        "TCP Beast output listen ports / TCP server(default: 0)",
    ),
    option(
        "net-kinetic-port",
        OptionKey::NetKineticPorts,
        Some("<ports>"),
        "TCP Kinetic (SBS-3/BaseStation binary) output listen ports / TCP server (default: 0)",
    ),
    option(
        "net-kinetic-forward-mlat",
        OptionKey::NetKineticForwardMlat,
        None,
        "Forward mlat results to the Kinetic output port, independent of --forward-mlat (default: off)",
    ),
    option(
        "net-kinetic-filter-category",
        OptionKey::NetKineticFilterCategory,
        Some("<list>"),
        "Kinetic output only: filter out ADS-B emitter categories, e.g. C0-C7,A1 (comma separated, ranges with '-', letters A-D, digits 0-7)",
    ),
    option(
        "net-kinetic-filter-hexcode",
        OptionKey::NetKineticFilterHexcode,
        Some("<list>"),
        "Kinetic output only: filter out ICAO hex addresses, e.g. 3C8E01-3C8E05,3C3EB9 (comma separated, ranges with '-')",
    ),
    option(
        "net-bi-port",
        OptionKey::NetBiPorts,
        Some("<ports>"),
        "TCP Beast input listen port / TCP server (default: 0)",
    ),
    option(
        "net-ro-port",
        OptionKey::NetRoPorts,
        Some("<ports>"),
        "TCP raw output listen port / TCP server (default: 0)",
    ),
    option(
        "net-ri-port",
        OptionKey::NetRiPorts,
        Some("<ports>"),
        "TCP raw input listen port / TCP server  (default: 0)",
    ),
    option(
        "net-uat-replay-port",
        OptionKey::NetUatReplayPorts,
        Some("<ports>"),
        "UAT replay output listen port / TCP server (default: 0)",
    ),
    option(
        "net-uat-in-port",
        OptionKey::NetUatInPorts,
        Some("<ports>"),
        "UAT input listen port / TCP server (default: 0)",
    ),
    option(
        "net-sbs-port",
        OptionKey::NetSbsPorts,
        Some("<ports>"),
        "TCP BaseStation output listen port / TCP server (default: 0)",
    ),
    option(
        "net-sbs-in-port",
        OptionKey::NetSbsInPorts,
        Some("<ports>"),
        "TCP BaseStation input listen port / TCP server (default: 0)",
    ),
    option(
        "net-sbs-jaero-port",
        OptionKey::NetJaeroPorts,
        Some("<ports>"),
        "TCP SBS Jaero output listen port / TCP server (default: 0)",
    ),
    option(
        "net-sbs-jaero-in-port",
        OptionKey::NetJaeroInPorts,
        Some("<ports>"),
        "TCP SBS Jaero input listen port / TCP server (default: 0)",
    ),
    option(
        "net-asterix-out-port",
        OptionKey::NetAsterixOutPorts,
        Some("<ports>"),
        "TCP Asterix output listen port / TCP server (default: 0)",
    ),
    option(
        "net-asterix-in-port",
        OptionKey::NetAsterixInPorts,
        Some("<ports>"),
        "TCP Asterix input listen port / TCP server (default: 0)",
    ),
    option(
        "net-asterix-reduce",
        OptionKey::NetAsterixReduce,
        None,
        "Apply beast reduce logic and interval to ASTERIX outputs",
    ),
    option(
        "net-vrs-port",
        OptionKey::NetVRSPorts,
        Some("<ports>"),
        "TCP VRS json output listen port / TCP server (default: 0)",
    ),
    option(
        "net-vrs-interval",
        OptionKey::NetVRSInterval,
        Some("<seconds>"),
        "TCP VRS json output interval (default: 5.0)",
    ),
    option(
        "net-json-port",
        OptionKey::NetJsonPorts,
        Some("<ports>"),
        "TCP json position output listen port / TCP server, sends one line with a json object containing aircraft details for every position received (default: 0) (consider raising --net-ro-size to 8192 for less fragmentation if this is a concern)",
    ),
    option(
        "net-json-port-interval",
        OptionKey::NetJsonPortInterval,
        Some("<seconds>"),
        "Set minimum interval between outputs per aircraft for TCP json output, default: 0.0 (every position)",
    ),
    option(
        "net-json-port-include-noposition",
        OptionKey::NetJsonPortNoPos,
        None,
        "TCP json position output: include aircraft without position (state is sent for aircraft for every DF11 with CRC if the aircraft hasn't sent a position in the last 10 seconds and interval allowing)",
    ),
    option(
        "net-json-port-wind-triggered",
        OptionKey::NetJsonPortWindTriggered,
        None,
        "TCP json position output: instead of emitting when a new position is calculated, only emit when the wind was calculated now based on data from the last 2.5 seconds and the position is no older than 2.5 seconds",
    ),
    option(
        "net-api-port",
        OptionKey::NetApiPorts,
        Some("<port>"),
        "http API listen port (in contrast to other listeners, only a single port is allowed) (update frequency controlled by write-json-every parameter) (default: 0)",
    ),
    option(
        "api-shutdown-delay",
        OptionKey::ApiShutdownDelay,
        Some("<seconds>"),
        "Shutdown delay to server remaining API queries, new queries get a 503 response (default: 0)",
    ),
    option(
        "tar1090-use-api",
        OptionKey::Tar1090UseApi,
        None,
        "when running with globe-index, signal tar1090 use the readsb API to get data, requires webserver mapping of /tar1090/re-api to proxy_pass the requests to the --net-api-port, see nginx-readsb-api.conf in the tar1090 repository for details",
    ),
    option(
        "net-beast-reduce-out-port",
        OptionKey::NetBeastReducePorts,
        Some("<ports>"),
        "TCP BeastReduce output listen port / TCP server (default: 0)",
    ),
    option(
        "net-beast-reduce-interval",
        OptionKey::NetBeastReduceInterval,
        Some("<seconds>"),
        "BeastReduce data update interval, longer means less data (default: 0.250, valid range: 0.000 - 14.999)",
    ),
    option(
        "net-beast-reduce-optimize-for-mlat",
        OptionKey::NetBeastReduceOptimizeMlat,
        None,
        "BeastReduce output: keep all messages relevant to mlat-client",
    ),
    option(
        "net-beast-reduce-filter-dist",
        OptionKey::NetBeastReduceFilterDist,
        Some("<distance in nmi>"),
        "beast-reduce: remove aircraft which are further than distance from the receiver (use negative distance to filter planes without position as well)",
    ),
    option(
        "net-beast-reduce-filter-alt",
        OptionKey::NetBeastReduceFilterAlt,
        Some("<pressure altitude in ft>"),
        "beast-reduce: remove aircraft which are above altitude",
    ),
    option(
        "net-sbs-reduce",
        OptionKey::NetSbsReduce,
        None,
        "Apply beast reduce logic and interval to SBS outputs",
    ),
    option(
        "net-receiver-id",
        OptionKey::NetReceiverId,
        None,
        "forward receiver ID",
    ),
    option(
        "net-ingest",
        OptionKey::NetIngest,
        None,
        "primary ingest node",
    ),
    option(
        "net-garbage",
        OptionKey::Garbage,
        Some("<ports>"),
        "timeout receivers, output messages from timed out receivers as beast on <ports>",
    ),
    option(
        "decode-threads",
        OptionKey::DecodeThreads,
        Some("<n>"),
        "Number of decode threads, either 1 or 2 (default: 1). Only use 2 when you have beast traffic > 200 MBit/s, expect 1.4x speedup for 2x CPU",
    ),
    option(
        "uuid-file",
        OptionKey::UuidFile,
        Some("<path>"),
        "path to UUID file",
    ),
    option(
        "uuid",
        OptionKey::Uuid,
        Some("<UUID>"),
        "UUID to send with beast_reduce_plus_out, generate one using this command: cat /proc/sys/kernel/random/uuid",
    ),
    option(
        "net-ro-size",
        OptionKey::NetRoSize,
        Some("<size>"),
        "TCP output flush size (maximum amount of internally buffered data before writing to network) (default: 1280)",
    ),
    option(
        "net-ro-interval",
        OptionKey::NetRoInterval,
        Some("<seconds>"),
        "TCP output flush interval in seconds (maximum delay between placing data in the output buffer and sending)(default: 0.05, valid values 0.0 - 1.0)",
    ),
    option(
        "net-ro-interval-beast-reduce",
        OptionKey::NetRoIntervalBeastReduce,
        Some("<seconds>"),
        "TCP output flush interval in seconds for beast-reduce outputs (default: value from --net-ro-interval, valid values 0.0 - 1.0)",
    ),
    option(
        "net-connector-delay",
        OptionKey::NetConnectorDelay,
        Some("<seconds>"),
        "Outbound re-connection delay (default: 15)",
    ),
    option(
        "net-heartbeat",
        OptionKey::NetHeartbeat,
        Some("<rate>"),
        "TCP heartbeat rate in seconds (default: 60 sec; 0 to disable)",
    ),
    option(
        "net-buffer",
        OptionKey::NetBuffer,
        Some("<n>"),
        "control some buffer sizes: 8KB * (2^n) (default: n=1, 16KB)",
    ),
    option(
        "net-verbatim",
        OptionKey::NetVerbatim,
        None,
        "Forward messages unchanged",
    ),
    option(
        "sdr-buffer-size",
        OptionKey::SdrBufSize,
        Some("<KiB>"),
        "SDR buffer / USB transfer size in kibibytes (default: 128 which is equivalent to around 28 ms using rtl-sdr, option might be ignored in future versions)",
    ),
    header("Modes-S Beast options, use with --device-type modesbeast:"),
    option(
        "beast-serial",
        OptionKey::BeastSerial,
        Some("<path>"),
        "Path to Beast serial device (default /dev/ttyUSB0)",
    ),
    option(
        "beast-df1117-on",
        OptionKey::BeastDF1117,
        None,
        "Turn ON DF11/17-only filter",
    ),
    option(
        "beast-mlat-off",
        OptionKey::BeastMlatTimeOff,
        None,
        "Turn OFF MLAT time stamps",
    ),
    option(
        "beast-crc-off",
        OptionKey::BeastCrcOff,
        None,
        "Turn OFF CRC checking",
    ),
    option(
        "beast-df045-on",
        OptionKey::BeastDF045,
        None,
        "Turn ON DF0/4/5 filter",
    ),
    option(
        "beast-fec-off",
        OptionKey::BeastFecOff,
        None,
        "Turn OFF forward error correction",
    ),
    option(
        "beast-modeac",
        OptionKey::BeastModeAc,
        None,
        "Turn ON mode A/C",
    ),
    option(
        "beast-baudrate",
        OptionKey::BeastBaudrate,
        Some("<baud>"),
        "Override Baudrate (default rate 3000000 baud, try 1000000 / 921600 as alternatives)",
    ),
    header("GNS HULC options, use with --device-type gnshulc:"),
    doc_row("Beast binary and HULC protocol input with hardware handshake enabled."),
    option(
        "beast-serial",
        OptionKey::BeastSerial,
        Some("<path>"),
        "Path to GNS HULC serial device (default /dev/ttyUSB0)",
    ),
    header("ifile-specific options, use with --device-type ifile:"),
    option(
        "ifile",
        OptionKey::IfileName,
        Some("<path>"),
        "Read samples from given file ('-' for stdin)",
    ),
    option(
        "iformat",
        OptionKey::IfileFormat,
        Some("<type>"),
        "Set sample format (UC8, SC16, SC16Q11)",
    ),
    option(
        "throttle",
        OptionKey::IfileThrottle,
        None,
        "Process samples at the original capture speed",
    ),
    header("Help options:"),
];

/// The option table of the `viewadsb` personality (`optionsViewadsb`): 19
/// rows, 16 of them named.
pub static VIEWADSB_OPTIONS: &[OptionRow] = &[
    header("General options:"),
    option(
        "lat",
        OptionKey::Lat,
        Some("<lat>"),
        "Reference/receiver surface latitude",
    ),
    option(
        "lon",
        OptionKey::Lon,
        Some("<lon>"),
        "Reference/receiver surface longitude",
    ),
    option(
        "no-interactive",
        OptionKey::NoInteractive,
        None,
        "Disable interactive mode, print to stdout",
    ),
    option(
        "interactive-ttl",
        OptionKey::InteractiveTTL,
        Some("<sec>"),
        "Remove from list if idle for <sec> (default: 60)",
    ),
    option(
        "modeac",
        OptionKey::ModeAc,
        None,
        "Enable decoding of SSR Modes 3/A & 3/C",
    ),
    option(
        "max-range",
        OptionKey::MaxRange,
        Some("<dist>"),
        "Absolute maximum range for position decoding (in nm, default: 300)",
    ),
    option(
        "fix",
        OptionKey::Fix,
        None,
        "Enable CRC single-bit error correction (default)",
    ),
    option(
        "no-fix",
        OptionKey::NoFix,
        None,
        "Disable CRC single-bit error correction",
    ),
    option("metric", OptionKey::Metric, None, "Use metric units"),
    option(
        "show-only",
        OptionKey::ShowOnly,
        Some("<addr>"),
        "Show only messages by given ICAO on stdout",
    ),
    option(
        "filter-DF",
        OptionKey::FilterDF,
        Some("<type>"),
        "Only network forward and display decoded ModeS messages on stdout only show this DF type",
    ),
    option(
        "receiver-focus",
        OptionKey::ReceiverFocus,
        Some("<receiverId>"),
        "only process messages from receiverId",
    ),
    option(
        "cpr-focus",
        OptionKey::CprFocus,
        Some("<hex>"),
        "show CPR details for this hex",
    ),
    option("quiet", OptionKey::Quiet, None, "Disable output (default)"),
    option(
        "debug",
        OptionKey::Debug,
        Some("<flags>"),
        "Debug mode (verbose), n: network, P: CPR, S: speed check",
    ),
    header("Network options:"),
    option(
        "net-connector",
        OptionKey::NetConnector,
        Some("<IP,PORT,protocol>"),
        "connect as TCP client to listen port / TCP server at IP and PORT, can be specified multiple times (viewadsb default: --net-connector 127.0.0.1,30005,beast_in viewadsb first usage overrides default, second usage adds another input/output) Protocols: beast_out, beast_reduce_out, beast_reduce_plus_out, beast_in, raw_out, raw_in, sbs_in, sbs_in_jaero, sbs_out, sbs_out_jaero, vrs_out, json_out, gpsd_in, uat_in, uat_replay_out, planefinder_in, asterix_in, asterix_out (one failover ip/address,port can be specified: primary-address,primary-port,protocol,failover-address,failover-port) (any position in the comma separated list can also be either silent_fail or uuid=<uuid>)",
    ),
    header("Help options:"),
];

#[cfg(test)]
mod tests {
    use super::{OptionRow, READSB_OPTIONS, RowFlags, VIEWADSB_OPTIONS, argp_maxlen};
    use crate::key::OptionKey;

    fn named(rows: &[OptionRow]) -> Vec<&OptionRow> {
        rows.iter().filter(|row| row.name.is_some()).collect()
    }

    fn find<'a>(rows: &'a [OptionRow], name: &str) -> &'a OptionRow {
        rows.iter()
            .find(|row| row.name == Some(name))
            .unwrap_or_else(|| panic!("no row named {name}"))
    }

    #[test]
    fn row_counts_match_the_reference_tables() {
        assert_eq!(READSB_OPTIONS.len(), 137);
        assert_eq!(VIEWADSB_OPTIONS.len(), 19);
        assert_eq!(named(READSB_OPTIONS).len(), 130);
        assert_eq!(named(VIEWADSB_OPTIONS).len(), 16);
    }

    #[test]
    fn readsb_has_129_distinct_names_and_viewadsb_16() {
        let distinct = |rows: &[OptionRow]| {
            let mut names: Vec<_> = rows.iter().filter_map(|row| row.name).collect();
            names.sort_unstable();
            names.dedup();
            names.len()
        };
        assert_eq!(distinct(READSB_OPTIONS), 129);
        assert_eq!(distinct(VIEWADSB_OPTIONS), 16);
    }

    #[test]
    fn rows_with_an_argument_are_counted_as_in_the_audit() {
        let with_arg = |rows: &[OptionRow]| rows.iter().filter(|row| row.arg.is_some()).count();
        assert_eq!(with_arg(READSB_OPTIONS), 85);
        assert_eq!(with_arg(VIEWADSB_OPTIONS), 10);
    }

    #[test]
    fn argp_maxlen_is_55_for_readsb_and_34_for_viewadsb() {
        assert_eq!(argp_maxlen(READSB_OPTIONS), 55);
        assert_eq!(argp_maxlen(VIEWADSB_OPTIONS), 34);
        assert_eq!(argp_maxlen(&[]), 2);
    }

    #[test]
    fn argp_maxlen_counts_hidden_rows() {
        let rows = [OptionRow {
            name: Some("abcdef"),
            key: Some(OptionKey::Lat),
            arg: Some("<x>"),
            flags: RowFlags::Hidden,
            doc: Some("hidden"),
        }];
        assert_eq!(argp_maxlen(&rows), 6 + 1 + 3 + 2);
    }

    #[test]
    fn exactly_four_readsb_rows_are_hidden_and_viewadsb_has_none() {
        let hidden: Vec<_> = READSB_OPTIONS
            .iter()
            .filter(|row| row.flags == RowFlags::Hidden)
            .filter_map(|row| row.name)
            .collect();
        assert_eq!(hidden, ["aggressive", "mlat", "dcfilter", "enable-biastee"]);
        assert!(
            VIEWADSB_OPTIONS
                .iter()
                .all(|row| row.flags != RowFlags::Hidden)
        );
    }

    #[test]
    fn rows_without_a_name_are_headers_or_doc_rows_with_no_key_or_arg() {
        for row in READSB_OPTIONS.iter().chain(VIEWADSB_OPTIONS) {
            assert_eq!(row.name.is_none(), row.key.is_none());
            assert!(row.doc.is_some());
            if row.name.is_none() {
                assert_eq!(row.arg, None);
                assert_ne!(row.flags, RowFlags::Hidden);
            } else {
                assert_ne!(row.flags, RowFlags::Doc);
            }
        }
        let headers = |rows: &[OptionRow]| {
            rows.iter()
                .filter(|row| row.name.is_none() && row.flags == RowFlags::None)
                .count()
        };
        let docs =
            |rows: &[OptionRow]| rows.iter().filter(|row| row.flags == RowFlags::Doc).count();
        assert_eq!((headers(READSB_OPTIONS), docs(READSB_OPTIONS)), (6, 1));
        assert_eq!((headers(VIEWADSB_OPTIONS), docs(VIEWADSB_OPTIONS)), (3, 0));
    }

    #[test]
    fn beast_serial_appears_twice_with_different_docs() {
        let rows: Vec<_> = READSB_OPTIONS
            .iter()
            .filter(|row| row.name == Some("beast-serial"))
            .collect();
        assert_eq!(rows.len(), 2);
        assert!(
            rows.iter()
                .all(|row| row.key == Some(OptionKey::BeastSerial))
        );
        assert!(rows.iter().all(|row| row.arg == Some("<path>")));
        assert_eq!(
            rows.first().and_then(|row| row.doc),
            Some("Path to Beast serial device (default /dev/ttyUSB0)")
        );
        assert_eq!(
            rows.get(1).and_then(|row| row.doc),
            Some("Path to GNS HULC serial device (default /dev/ttyUSB0)")
        );
    }

    #[test]
    fn viewadsb_options_are_a_subset_of_readsbs_by_name() {
        for row in VIEWADSB_OPTIONS.iter().filter(|row| row.name.is_some()) {
            let name = row.name.unwrap_or_default();
            if name == "net-connector" || name == "filter-DF" {
                continue;
            }
            let readsb = find(READSB_OPTIONS, name);
            assert_eq!(readsb.key, row.key, "{name}");
            assert_eq!(readsb.arg, row.arg, "{name}");
        }
    }

    #[test]
    fn preprocessor_values_are_baked_into_the_preamble_threshold_row() {
        let row = find(READSB_OPTIONS, "preamble-threshold");
        assert_eq!(row.arg, Some("<40-400>"));
        assert_eq!(
            row.doc,
            Some(
                "lower threshold --> more CPU usage (default: 58, pi zero / pi 1: 75, hot CPU 42)"
            )
        );
    }

    #[test]
    fn ac_hash_bits_keeps_the_macro_name_literal() {
        let row = find(READSB_OPTIONS, "ac-hash-bits");
        assert_eq!(
            row.doc,
            Some("Main hash map size: 2^n entries (default: AIRCRAFT_HASH_BITS)")
        );
    }

    #[test]
    fn c_escapes_are_decoded() {
        let binfmt = find(READSB_OPTIONS, "write-binCraft-old");
        assert_eq!(binfmt.doc, Some("write old gzipped binCraft files\n"));
        let db = find(READSB_OPTIONS, "db-file");
        assert_eq!(
            db.doc,
            Some(
                "Default: \"none\" (as of writing a compatible file is available here: https://github.com/wiedehopf/tar1090-db/tree/csv)"
            )
        );
    }

    #[test]
    fn the_reference_typos_are_preserved() {
        // Spelled with escapes in the table so the `typos` hook accepts them.
        let doc = |name| find(READSB_OPTIONS, name).doc.unwrap_or_default();
        assert!(doc("stats-every").contains("first inteval can be"));
        assert_eq!(
            doc("write-state-only-on-exit"),
            "Don't continously update state."
        );
        assert!(doc("dump-beast").ends_with("a new file evey interval seconds"));
    }

    #[test]
    fn no_sdr_backend_rows_are_present() {
        for absent in [
            "device",
            "enable-agc",
            "ppm",
            "bladerf-fpga",
            "hackrf-vgagain",
            "pluto-uri",
            "soapy-device",
        ] {
            assert!(
                READSB_OPTIONS.iter().all(|row| row.name != Some(absent)),
                "{absent}"
            );
        }
        assert!(find(READSB_OPTIONS, "interactive").name.is_some());
    }

    #[test]
    fn push_spec_formats_name_and_argument() {
        let mut out = Vec::new();
        find(READSB_OPTIONS, "lat").push_spec(&mut out);
        find(READSB_OPTIONS, "quiet").push_spec(&mut out);
        assert_eq!(out, b"--lat=<lat>--quiet");
        let mut none = Vec::new();
        if let Some(header) = READSB_OPTIONS.first() {
            header.push_spec(&mut none);
        }
        assert_eq!(none, b"");
    }
}
