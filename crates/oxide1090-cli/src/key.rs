// Copyright (C) 2026 Fred Clausen
// SPDX-License-Identifier: GPL-3.0-or-later
//
// Derived from readsb's `readsb.c / readsb.h` at the parity commit
// a20dff7f031edd18586d47d5995aeb13865e5b87. The notices of the original follow.
//
// Part of readsb, a Mode-S/ADSB/TIS message decoder.
//
// readsb.c: main program & miscellany
//
// Copyright (c) 2019 Michael Wolf <michael@mictronics.de>
//
// This code is based on a detached fork of dump1090-fa.
//
// Copyright (c) 2014-2016 Oliver Jowett <oliver@mutability.co.uk>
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
//
// This file incorporates work covered by the following copyright and
// license:
//
// Copyright (C) 2012 by Salvatore Sanfilippo <antirez@gmail.com>
//
// All rights reserved.
//
// Redistribution and use in source and binary forms, with or without
// modification, are permitted provided that the following conditions are
// met:
//
//  *  Redistributions of source code must retain the above copyright
//     notice, this list of conditions and the following disclaimer.
//
//  *  Redistributions in binary form must reproduce the above copyright
//     notice, this list of conditions and the following disclaimer in the
//     documentation and/or other materials provided with the distribution.
//
// THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS
// "AS IS" AND ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT
// LIMITED TO, THE IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS FOR
// A PARTICULAR PURPOSE ARE DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT
// HOLDER OR CONTRIBUTORS BE LIABLE FOR ANY DIRECT, INDIRECT, INCIDENTAL,
// SPECIAL, EXEMPLARY, OR CONSEQUENTIAL DAMAGES (INCLUDING, BUT NOT
// LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR SERVICES; LOSS OF USE,
// DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER CAUSED AND ON ANY
// THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY, OR TORT
// (INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE
// OF THIS SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.

//! The option keys: one variant per `Opt*` constant of `readsb.h`'s option
//! enum that has a row in a default-build option table.
//!
//! The C constants start at 700 and exist so `parse_opt` can `switch` on the
//! key of the row `getopt_long` selected. The Rust constants are an ordinary
//! enum in the same order, without the `Opt` prefix; the numeric values are
//! never observable, so they are not reproduced. Constants whose only rows are
//! compiled out of the default build (`OptDevice` and the options of the
//! optional SDR backends) have no variant: the task that adds a backend adds
//! them.

/// One command-line option key.
///
/// One variant per `Opt*` constant of `readsb.h`'s option enum that has a row
/// in a default-build option table, in the same order and without the `Opt`
/// prefix. The numeric values of the C constants are never observable, so they
/// are not reproduced.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum OptionKey {
    /// The `--device-type` option (readsb `OptDeviceType`).
    DeviceType,
    /// The `--gain` option (readsb `OptGain`).
    Gain,
    /// The `--freq` option (readsb `OptFreq`).
    Freq,
    /// The `--interactive` option (readsb `OptInteractive`).
    Interactive,
    /// The `--no-interactive` option (readsb `OptNoInteractive`).
    NoInteractive,
    /// The `--interactive-ttl` option (readsb `OptInteractiveTTL`).
    InteractiveTTL,
    /// The `--raw` option (readsb `OptRaw`).
    Raw,
    /// The `--preamble-threshold` option (readsb `OptPreambleThreshold`).
    PreambleThreshold,
    /// The `--modeac` option (readsb `OptModeAc`).
    ModeAc,
    /// The `--modeac-auto` option (readsb `OptModeAcAuto`).
    ModeAcAuto,
    /// The `--forward-mlat` option (readsb `OptForwardMlat`).
    ForwardMlat,
    /// The `--forward-mlat-sbs` option (readsb `OptForwardMlatSbs`).
    ForwardMlatSbs,
    /// The `--lat` option (readsb `OptLat`).
    Lat,
    /// The `--lon` option (readsb `OptLon`).
    Lon,
    /// The `--max-range` option (readsb `OptMaxRange`).
    MaxRange,
    /// The `--fix` option (readsb `OptFix`).
    Fix,
    /// The `--no-fix` option (readsb `OptNoFix`).
    NoFix,
    /// The `--no-fix-df` option (readsb `OptNoFixDf`).
    NoFixDf,
    /// The `--aggressive` option (readsb `OptAggressive`).
    Aggressive,
    /// The `--mlat` option (readsb `OptMlat`).
    Mlat,
    /// The `--auto-exit` option (readsb `OptAutoExit`).
    AutoExit,
    /// The `--stats` option (readsb `OptStats`).
    Stats,
    /// The `--stats-range` option (readsb `OptStatsRange`).
    StatsRange,
    /// The `--stats-every` option (readsb `OptStatsEvery`).
    StatsEvery,
    /// The `--range-outline-hours` option (readsb `OptRangeOutlineDuration`).
    RangeOutlineDuration,
    /// The `--onlyaddr` option (readsb `OptOnlyAddr`).
    OnlyAddr,
    /// The `--metric` option (readsb `OptMetric`).
    Metric,
    /// The `--gnss` option (readsb `OptGnss`).
    Gnss,
    /// The `--snip` option (readsb `OptSnip`).
    Snip,
    /// The `--debug` option (readsb `OptDebug`).
    Debug,
    /// The `--devel` option (readsb `OptDevel`).
    Devel,
    /// The `--receiver-focus` option (readsb `OptReceiverFocus`).
    ReceiverFocus,
    /// The `--cpr-focus` option (readsb `OptCprFocus`).
    CprFocus,
    /// The `--leg-focus` option (readsb `OptLegFocus`).
    LegFocus,
    /// The `--trace-focus` option (readsb `OptTraceFocus`).
    TraceFocus,
    /// The `--quiet` option (readsb `OptQuiet`).
    Quiet,
    /// The `--show-only` option (readsb `OptShowOnly`).
    ShowOnly,
    /// The `--process-only` option (readsb `OptProcessOnly`).
    ProcessOnly,
    /// The `--filter-DF` option (readsb `OptFilterDF`).
    FilterDF,
    /// The `--write-json` option (readsb `OptJsonDir`).
    JsonDir,
    /// The `--write-json-gzip` option (readsb `OptJsonGzip`).
    JsonGzip,
    /// The `--write-json-binCraft-only` option (readsb `OptJsonOnlyBin`).
    JsonOnlyBin,
    /// The `--write-binCraft-old` option (readsb `OptEnableBinGz`).
    EnableBinGz,
    /// The `--json-reliable` option (readsb `OptJsonReliable`).
    JsonReliable,
    /// The `--json-separate-alt-ground` option (readsb `OptJsonSeparateGround`).
    JsonSeparateGround,
    /// The `--position-persistence` option (readsb `OptPositionPersistence`).
    PositionPersistence,
    /// The `--jaero-timeout` option (readsb `OptJaeroTimeout`).
    JaeroTimeout,
    /// The `--db-file` option (readsb `OptDbFile`).
    DbFile,
    /// The `--db-file-lt` option (readsb `OptDbFileLongtype`).
    DbFileLongtype,
    /// The `--write-prom` option (readsb `OptPromFile`).
    PromFile,
    /// The `--write-globe-history` option (readsb `OptGlobeHistoryDir`).
    GlobeHistoryDir,
    /// The `--write-state` option (readsb `OptStateDir`).
    StateDir,
    /// The `--write-state-every` option (readsb `OptStateInterval`).
    StateInterval,
    /// The `--write-state-only-on-exit` option (readsb `OptStateOnlyOnExit`).
    StateOnlyOnExit,
    /// The `--heatmap` option (readsb `OptHeatmap`).
    Heatmap,
    /// The `--heatmap-dir` option (readsb `OptHeatmapDir`).
    HeatmapDir,
    /// The `--dump-beast` option (readsb `OptDumpBeastDir`).
    DumpBeastDir,
    /// The `--write-json-every` option (readsb `OptJsonTime`).
    JsonTime,
    /// The `--json-location-accuracy` option (readsb `OptJsonLocAcc`).
    JsonLocAcc,
    /// The `--write-json-globe-index` option (readsb `OptJsonGlobeIndex`).
    JsonGlobeIndex,
    /// The `--ac-hash-bits` option (readsb `OptAcHashBits`).
    AcHashBits,
    /// The `--max-aircraft` option (readsb `OptMaxAircraft`).
    MaxAircraft,
    /// The `--json-trace-interval` option (readsb `OptJsonTraceInt`).
    JsonTraceInt,
    /// The `--json-trace-hist-only` option (readsb `OptJsonTraceHistOnly`).
    JsonTraceHistOnly,
    /// The `--full-trace-dir` option (readsb `OptFullTraceDir`).
    FullTraceDir,
    /// The `--dcfilter` option (readsb `OptDcFilter`).
    DcFilter,
    /// The `--enable-biastee` option (readsb `OptBiasTee`).
    BiasTee,
    /// The `--net` option (readsb `OptNet`).
    Net,
    /// The `--net-only` option (readsb `OptNetOnly`).
    NetOnly,
    /// The `--net-bind-address` option (readsb `OptNetBindAddr`).
    NetBindAddr,
    /// The `--net-ri-port` option (readsb `OptNetRiPorts`).
    NetRiPorts,
    /// The `--net-ro-port` option (readsb `OptNetRoPorts`).
    NetRoPorts,
    /// The `--net-uat-replay-port` option (readsb `OptNetUatReplayPorts`).
    NetUatReplayPorts,
    /// The `--net-uat-in-port` option (readsb `OptNetUatInPorts`).
    NetUatInPorts,
    /// The `--net-sbs-port` option (readsb `OptNetSbsPorts`).
    NetSbsPorts,
    /// The `--net-sbs-in-port` option (readsb `OptNetSbsInPorts`).
    NetSbsInPorts,
    /// The `--net-sbs-jaero-port` option (readsb `OptNetJaeroPorts`).
    NetJaeroPorts,
    /// The `--net-sbs-jaero-in-port` option (readsb `OptNetJaeroInPorts`).
    NetJaeroInPorts,
    /// The `--net-bi-port` option (readsb `OptNetBiPorts`).
    NetBiPorts,
    /// The `--net-bo-port` option (readsb `OptNetBoPorts`).
    NetBoPorts,
    /// The `--net-kinetic-port` option (readsb `OptNetKineticPorts`).
    NetKineticPorts,
    /// The `--net-kinetic-forward-mlat` option (readsb `OptNetKineticForwardMlat`).
    NetKineticForwardMlat,
    /// The `--net-kinetic-filter-category` option (readsb `OptNetKineticFilterCategory`).
    NetKineticFilterCategory,
    /// The `--net-kinetic-filter-hexcode` option (readsb `OptNetKineticFilterHexcode`).
    NetKineticFilterHexcode,
    /// The `--net-asterix-in-port` option (readsb `OptNetAsterixInPorts`).
    NetAsterixInPorts,
    /// The `--net-asterix-out-port` option (readsb `OptNetAsterixOutPorts`).
    NetAsterixOutPorts,
    /// The `--net-asterix-reduce` option (readsb `OptNetAsterixReduce`).
    NetAsterixReduce,
    /// The `--net-beast-reduce-out-port` option (readsb `OptNetBeastReducePorts`).
    NetBeastReducePorts,
    /// The `--net-beast-reduce-interval` option (readsb `OptNetBeastReduceInterval`).
    NetBeastReduceInterval,
    /// The `--net-beast-reduce-optimize-for-mlat` option (readsb `OptNetBeastReduceOptimizeMlat`).
    NetBeastReduceOptimizeMlat,
    /// The `--net-beast-reduce-filter-alt` option (readsb `OptNetBeastReduceFilterAlt`).
    NetBeastReduceFilterAlt,
    /// The `--net-beast-reduce-filter-dist` option (readsb `OptNetBeastReduceFilterDist`).
    NetBeastReduceFilterDist,
    /// The `--net-sbs-reduce` option (readsb `OptNetSbsReduce`).
    NetSbsReduce,
    /// The `--net-vrs-port` option (readsb `OptNetVRSPorts`).
    NetVRSPorts,
    /// The `--net-vrs-interval` option (readsb `OptNetVRSInterval`).
    NetVRSInterval,
    /// The `--net-json-port` option (readsb `OptNetJsonPorts`).
    NetJsonPorts,
    /// The `--net-json-port-interval` option (readsb `OptNetJsonPortInterval`).
    NetJsonPortInterval,
    /// The `--net-json-port-include-noposition` option (readsb `OptNetJsonPortNoPos`).
    NetJsonPortNoPos,
    /// The `--net-json-port-wind-triggered` option (readsb `OptNetJsonPortWindTriggered`).
    NetJsonPortWindTriggered,
    /// The `--net-api-port` option (readsb `OptNetApiPorts`).
    NetApiPorts,
    /// The `--api-shutdown-delay` option (readsb `OptApiShutdownDelay`).
    ApiShutdownDelay,
    /// The `--tar1090-use-api` option (readsb `OptTar1090UseApi`).
    Tar1090UseApi,
    /// The `--net-ro-size` option (readsb `OptNetRoSize`).
    NetRoSize,
    /// The `--net-ro-interval` option (readsb `OptNetRoInterval`).
    NetRoInterval,
    /// The `--net-ro-interval-beast-reduce` option (readsb `OptNetRoIntervalBeastReduce`).
    NetRoIntervalBeastReduce,
    /// The `--net-connector` option (readsb `OptNetConnector`).
    NetConnector,
    /// The `--net-connector-delay` option (readsb `OptNetConnectorDelay`).
    NetConnectorDelay,
    /// The `--net-heartbeat` option (readsb `OptNetHeartbeat`).
    NetHeartbeat,
    /// The `--net-buffer` option (readsb `OptNetBuffer`).
    NetBuffer,
    /// The `--net-verbatim` option (readsb `OptNetVerbatim`).
    NetVerbatim,
    /// The `--net-receiver-id` option (readsb `OptNetReceiverId`).
    NetReceiverId,
    /// The `--write-receiver-id-json` option (readsb `OptNetReceiverIdJson`).
    NetReceiverIdJson,
    /// The `--net-ingest` option (readsb `OptNetIngest`).
    NetIngest,
    /// The `--sdr-buffer-size` option (readsb `OptSdrBufSize`).
    SdrBufSize,
    /// The `--net-garbage` option (readsb `OptGarbage`).
    Garbage,
    /// The `--decode-threads` option (readsb `OptDecodeThreads`).
    DecodeThreads,
    /// The `--uuid-file` option (readsb `OptUuidFile`).
    UuidFile,
    /// The `--uuid` option (readsb `OptUuid`).
    Uuid,
    /// The `--beast-serial` option (readsb `OptBeastSerial`).
    BeastSerial,
    /// The `--beast-baudrate` option (readsb `OptBeastBaudrate`).
    BeastBaudrate,
    /// The `--beast-df1117-on` option (readsb `OptBeastDF1117`).
    BeastDF1117,
    /// The `--beast-df045-on` option (readsb `OptBeastDF045`).
    BeastDF045,
    /// The `--beast-mlat-off` option (readsb `OptBeastMlatTimeOff`).
    BeastMlatTimeOff,
    /// The `--beast-crc-off` option (readsb `OptBeastCrcOff`).
    BeastCrcOff,
    /// The `--beast-fec-off` option (readsb `OptBeastFecOff`).
    BeastFecOff,
    /// The `--beast-modeac` option (readsb `OptBeastModeAc`).
    BeastModeAc,
    /// The `--ifile` option (readsb `OptIfileName`).
    IfileName,
    /// The `--iformat` option (readsb `OptIfileFormat`).
    IfileFormat,
    /// The `--throttle` option (readsb `OptIfileThrottle`).
    IfileThrottle,
}
