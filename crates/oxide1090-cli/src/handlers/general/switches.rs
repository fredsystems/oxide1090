// Copyright (C) 2026 Fred Clausen
// SPDX-License-Identifier: GPL-3.0-or-later
//
// Derived from readsb's `readsb.c` (`parse_opt`) at the parity commit
// 6a8287d7ad275fd3663918c74e6a7c2765b06a7e. The notices of the original follow.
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

//! The General options that take no argument: each sets, or for a few clears, one flag.
//!
//! Most are idempotent and nothing clears them. The ones that interact are `--interactive`,
//! `--no-interactive`, and `--quiet` (they share `interactive` and `quiet`), `--fix`, `--no-fix`,
//! and `--aggressive` (they share `nfix_crc`; the last one wins), and `--stats`, which sets its
//! interval only while that interval is still unset.

use crate::config::{Config, CrcFixMode};
use crate::key::OptionKey;

/// The value readsb gives `stats_display_interval` for `--stats`: `1 << 60`, "never".
const STATS_NEVER: i64 = 1 << 60;

/// Applies `key` if it is a General option without an argument; `false` when it is not.
pub(super) const fn parse(key: OptionKey, config: &mut Config) -> bool {
    decoding(key, config) || display(key, config) || output(key, config)
}

/// `--fix`, `--no-fix`, `--no-fix-df`, `--aggressive`, and the decoder flags (`readsb.c:1709-1749`,
/// `1775-1795`).
const fn decoding(key: OptionKey, config: &mut Config) -> bool {
    match key {
        OptionKey::DcFilter => config.device.dc_filter = true,
        OptionKey::BiasTee => config.device.biastee = true,
        OptionKey::Fix => config.decode.nfix_crc = CrcFixMode::OneBit,
        OptionKey::NoFix => config.decode.nfix_crc = CrcFixMode::Off,
        OptionKey::NoFixDf => config.decode.fix_df = false,
        OptionKey::Aggressive => config.decode.nfix_crc = CrcFixMode::TwoBit,
        OptionKey::Raw => config.decode.raw = true,
        OptionKey::ModeAc => config.decode.mode_ac = true,
        OptionKey::ModeAcAuto => config.decode.mode_ac_auto = true,
        OptionKey::Mlat => config.decode.mlat = true,
        OptionKey::ForwardMlat => config.decode.forward_mlat = true,
        OptionKey::ForwardMlatSbs => config.decode.forward_mlat_sbs = true,
        _ => return false,
    }
    true
}

/// `--quiet`, `--interactive`, `--no-interactive`, and the display flags
/// (`readsb.c:1742-1749`, `1784-1799`, `1816-1822`).
const fn display(key: OptionKey, config: &mut Config) -> bool {
    match key {
        OptionKey::Quiet => config.decode.quiet = true,
        OptionKey::Interactive => {
            config.decode.interactive = true;
            config.decode.quiet = true;
        }
        OptionKey::NoInteractive => {
            config.decode.interactive = false;
            if config.decode.viewadsb {
                config.decode.quiet = false;
            }
        }
        OptionKey::OnlyAddr => config.decode.onlyaddr = true,
        OptionKey::Metric => config.decode.metric = true,
        OptionKey::Gnss => config.decode.use_gnss = true,
        OptionKey::StatsRange => config.decode.stats_range_histo = true,
        OptionKey::Stats => {
            if config.decode.stats_display_interval == 0 {
                config.decode.stats_display_interval = STATS_NEVER;
            }
        }
        _ => return false,
    }
    true
}

/// The output flags (`readsb.c:1879-1881`, `1923-1925`, `1938-1943`, `1967-1969`, `2124-2126`).
const fn output(key: OptionKey, config: &mut Config) -> bool {
    match key {
        OptionKey::StateOnlyOnExit => config.globe.state_only_on_exit = true,
        OptionKey::JsonGlobeIndex => config.json.json_globe_index = true,
        OptionKey::NetReceiverIdJson => config.json.net_receiver_id_json = true,
        OptionKey::JsonGzip => config.json.json_gzip = true,
        OptionKey::EnableBinGz => config.json.enable_bin_gz = true,
        OptionKey::DbFileLongtype => config.json.json_longtype = true,
        _ => return false,
    }
    true
}
