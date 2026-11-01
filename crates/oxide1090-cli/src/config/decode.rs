// Copyright (C) 2026 Fred Clausen
// SPDX-License-Identifier: GPL-3.0-or-later
//
// Derived from readsb's `readsb.c` (`configSetDefaults`) and `readsb.h`
// (`struct _Modes`) at the parity commit 6a8287d7ad275fd3663918c74e6a7c2765b06a7e.
// The notices of the original follow.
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

//! The decoding and display section of [`Config`](super::Config).
//!
//! Message decoding and display settings: error correction, Mode A/C, the
//! ICAO filters, the interactive and statistics display, and every field no
//! other section claims.

/// How many CRC bit errors readsb corrects (`nfix_crc`, `int8_t`).
///
/// `--fix` selects [`CrcFixMode::OneBit`], `--no-fix` [`CrcFixMode::Off`], and
/// the hidden `--aggressive` [`CrcFixMode::TwoBit`] (`MODES_MAX_BITERRORS`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CrcFixMode {
    /// No error correction (`0`).
    Off,
    /// Single-bit error correction, the default (`1`).
    OneBit,
    /// Two-bit error correction (`2`).
    TwoBit,
}

impl CrcFixMode {
    /// The C value of `nfix_crc`.
    #[must_use]
    pub const fn as_c(self) -> i8 {
        match self {
            Self::Off => 0,
            Self::OneBit => 1,
            Self::TwoBit => 2,
        }
    }
}

/// Decoding and display settings. Field names are readsb's C field names in snake case.
#[derive(Debug, Clone, PartialEq, Eq)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "mirrors readsb's C flag fields at the command-line parse boundary; consuming tasks convert to domain enums (PLAN_02 Activation Decisions)"
)]
pub struct DecodeConfig {
    /// Label of the task the hung-thread watchdog reports as running.
    pub current_task: Option<Vec<u8>>,
    /// Thread join timeout, in milliseconds.
    pub join_timeout: i64,
    /// Number of decode threads (`--decode-threads`).
    pub decode_threads: i32,
    /// Receiver table hash size, `2^n`; resized dynamically.
    pub receiver_table_hash_bits: i32,
    /// Number of CRC bit errors to correct.
    pub nfix_crc: CrcFixMode,
    /// Fix single-bit errors that become DF17 (`--no-fix-df` clears it).
    pub fix_df: bool,
    /// Only display messages with a good CRC.
    pub check_crc: bool,
    /// Raw output format (`--raw`).
    pub raw: bool,
    /// Decode SSR Modes A and C (`--modeac`).
    pub mode_ac: bool,
    /// Allow Beast commands to toggle Mode A/C (`--modeac-auto`).
    pub mode_ac_auto: bool,
    /// Decode every message, not only those that will be shown.
    pub decode_all: bool,
    /// Forward Beast MLAT results to the Beast output ports (`--forward-mlat`).
    pub forward_mlat: bool,
    /// Forward MLAT results to the SBS output ports (`--forward-mlat-sbs`).
    pub forward_mlat_sbs: bool,
    /// Suppress stdout (`--quiet`).
    pub quiet: bool,
    /// Interactive display mode (`--interactive`).
    pub interactive: bool,
    /// Collect and show a range histogram (`--stats-range`).
    pub stats_range_histo: bool,
    /// Print only ICAO addresses (`--onlyaddr`).
    pub onlyaddr: bool,
    /// Use metric units (`--metric`).
    pub metric: bool,
    /// Show GNSS altitudes when available (`--gnss`).
    pub use_gnss: bool,
    /// Display raw messages in Beast ASCII mode (`--mlat`).
    pub mlat: bool,
    /// Running as the viewer personality; set while parsing.
    pub viewadsb: bool,
    /// Filter by downlink format is enabled (`--filter-DF`).
    pub filter_df: u32,
    /// Bitset of downlink formats to show.
    pub filter_df_bitset: u32,
    /// Only show messages from this ICAO address; 0xff123456 means none.
    pub show_only: u32,
    /// Only process messages from this ICAO address; 0xff123456 means none.
    pub process_only: u32,
    /// Preamble threshold; zero means unset until post-parse configuration.
    pub preamble_threshold: u32,
    /// Interactive mode: remove idle aircraft after this many milliseconds.
    pub interactive_display_ttl: i64,
    /// Interval between statistics displays, in milliseconds.
    pub stats_display_interval: i64,
    /// Exit after this many milliseconds; zero means run indefinitely.
    pub auto_exit: i64,
}

impl DecodeConfig {
    /// The value `configSetDefaults` leaves in every field of this section.
    pub(super) fn defaults() -> Self {
        Self {
            current_task: Some(b"unset".to_vec()),
            join_timeout: 30_000,
            decode_threads: 1,
            receiver_table_hash_bits: 6,
            nfix_crc: CrcFixMode::OneBit,
            fix_df: true,
            check_crc: true,
            raw: false,
            mode_ac: false,
            mode_ac_auto: false,
            decode_all: false,
            forward_mlat: false,
            forward_mlat_sbs: false,
            quiet: false,
            interactive: false,
            stats_range_histo: false,
            onlyaddr: false,
            metric: false,
            use_gnss: false,
            mlat: false,
            viewadsb: false,
            filter_df: 0,
            filter_df_bitset: 0,
            show_only: 0xff12_3456,
            process_only: 0xff12_3456,
            preamble_threshold: 0,
            interactive_display_ttl: 60_000,
            stats_display_interval: 0,
            auto_exit: 0,
        }
    }
}
