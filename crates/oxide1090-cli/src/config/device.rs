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
//
// Derived also from readsb's `sdr_beast.c` (`beastInitConfig`, `BeastSettings`)
// and `sdr_ifile.c` (`ifileInitConfig`, `ifile`) at the same commit. The
// notices of those originals follow.
//
// sdr_beast.c: Mode-S Beast and GNS5894 support
//
// Copyright (c) 2019 Michael Wolf <michael@mictronics.de>
//
// sdr_ifile.c: "file" SDR support
//
// Copyright (c) 2019 Michael Wolf <michael@mictronics.de>
//
// This code is based on a detached fork of dump1090-fa.
//
// Copyright (c) 2014-2017 Oliver Jowett <oliver@mutability.co.uk>
// Copyright (c) 2017 FlightAware LLC
//
// These files are free software: you can redistribute them and/or modify
// them under the terms of the GNU General Public License as published by
// the Free Software Foundation, either version 3 of the License, or
// any later version.
//
// These files are distributed in the hope that they will be useful, but
// WITHOUT ANY WARRANTY; without even the implied warranty of
// MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the GNU
// General Public License for more details.
//
// You should have received a copy of the GNU General Public License
// along with this program.  If not, see <http://www.gnu.org/licenses/>.

//! The data-source section of [`Config`](super::Config).
//!
//! Data-source settings: the SDR type, gain and frequency, and the
//! file-static state of the Beast (`BeastSettings`) and `ifile` handlers.

/// Where readsb gets its data (`sdr_type_t`, `readsb.h`).
///
/// Every value of the C enumeration is kept so that error messages can name
/// back-ends the default build does not include. The default build supports
/// only [`SdrType::None`], [`SdrType::Ifile`], [`SdrType::ModesBeast`], and
/// [`SdrType::Gns`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SdrType {
    /// No data source (`SDR_NONE`, `0`), the default.
    None,
    /// A sample file (`SDR_IFILE`, `1`).
    Ifile,
    /// An RTL-SDR dongle (`SDR_RTLSDR`, `2`).
    RtlSdr,
    /// A bladeRF (`SDR_BLADERF`, `3`).
    BladeRf,
    /// A bladeRF micro (`SDR_MICROBLADERF`, `4`).
    MicroBladeRf,
    /// A `HackRF` (`SDR_HACKRF`, `5`).
    HackRf,
    /// A Mode-S Beast (`SDR_MODESBEAST`, `6`).
    ModesBeast,
    /// An ADALM-Pluto (`SDR_PLUTOSDR`, `7`).
    PlutoSdr,
    /// A `SoapySDR` device (`SDR_SOAPYSDR`, `8`).
    SoapySdr,
    /// A GNS HULC receiver (`SDR_GNS`, `9`).
    Gns,
}

impl SdrType {
    /// The C value of `sdr_type_t`.
    #[must_use]
    pub const fn as_c(self) -> i32 {
        match self {
            Self::None => 0,
            Self::Ifile => 1,
            Self::RtlSdr => 2,
            Self::BladeRf => 3,
            Self::MicroBladeRf => 4,
            Self::HackRf => 5,
            Self::ModesBeast => 6,
            Self::PlutoSdr => 7,
            Self::SoapySdr => 8,
            Self::Gns => 9,
        }
    }
}

/// The `--iformat` sample format (`input_format_t`, `convert.h`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IfileFormat {
    /// Unsigned 8-bit I/Q (`INPUT_UC8`, `0`), the default.
    Uc8,
    /// Signed 16-bit I/Q (`INPUT_SC16`, `1`).
    Sc16,
    /// Signed 16-bit I/Q, 11 significant bits (`INPUT_SC16Q11`, `2`).
    Sc16Q11,
}

impl IfileFormat {
    /// The C value of `input_format_t`.
    #[must_use]
    pub const fn as_c(self) -> i32 {
        match self {
            Self::Uc8 => 0,
            Self::Sc16 => 1,
            Self::Sc16Q11 => 2,
        }
    }
}

/// The parse-set members of `sdr_ifile.c`'s file-static `ifile`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IfileConfig {
    /// The `--ifile` path (`-` for stdin).
    pub filename: Option<Vec<u8>>,
    /// The `--iformat` sample format.
    pub input_format: IfileFormat,
    /// Process samples at the original capture speed (`--throttle`).
    pub throttle: bool,
}

impl IfileConfig {
    /// `ifileInitConfig`.
    const fn defaults() -> Self {
        Self {
            filename: None,
            input_format: IfileFormat::Uc8,
            throttle: false,
        }
    }
}

/// The parse-set members of `sdr_beast.c`'s file-static `BeastSettings`.
#[derive(Debug, Clone, PartialEq, Eq)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "mirrors readsb's C flag fields at the command-line parse boundary; consuming tasks convert to domain enums (PLAN_02 Activation Decisions)"
)]
pub struct BeastConfig {
    /// Turn on the DF0/4/5 filter (`--beast-df045-on`).
    pub filter_df045: bool,
    /// Turn on the DF11/17-only filter (`--beast-df1117-on`).
    pub filter_df1117: bool,
    /// Turn on Mode A/C (`--beast-modeac`).
    pub mode_ac: bool,
    /// MLAT time stamps are on (`--beast-mlat-off` clears it).
    pub mlat_timestamp: bool,
    /// Forward error correction is on (`--beast-fec-off` clears it).
    pub fec: bool,
    /// CRC checking is on (`--beast-crc-off` clears it).
    pub crc: bool,
}

impl BeastConfig {
    /// `beastInitConfig`.
    const fn defaults() -> Self {
        Self {
            filter_df045: false,
            filter_df1117: false,
            mode_ac: false,
            mlat_timestamp: true,
            fec: true,
            crc: true,
        }
    }
}

/// Data-source settings. Field names are readsb's C field names in snake case.
#[derive(Debug, Clone, PartialEq, Eq)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "mirrors readsb's C flag fields at the command-line parse boundary; consuming tasks convert to domain enums (PLAN_02 Activation Decisions)"
)]
pub struct DeviceConfig {
    /// SDR buffer / USB transfer size in bytes (`--sdr-buffer-size`, given in KiB).
    pub sdr_buf_size: u32,
    /// Samples per SDR buffer; derived from `sdr_buf_size` after parsing.
    pub sdr_buf_samples: u32,
    /// SDR device index or serial (`--device`; not in the default build, so always unset).
    pub dev_name: Option<Vec<u8>>,
    /// Automatic gain control is enabled.
    pub auto_gain: bool,
    /// Suppress automatic-gain adjustment messages.
    pub gain_quiet: bool,
    /// Startup gain state (`parseGainOpt` sets it to 8).
    pub gain_startup: i8,
    /// The raw `--gain` argument, parsed after the command line is read.
    pub gain_arg: Option<Vec<u8>>,
    /// Automatic gain: loud-sample threshold.
    pub loud_threshold: u32,
    /// Automatic gain: lower noise threshold.
    pub noise_low_threshold: u32,
    /// Automatic gain: upper noise threshold.
    pub noise_high_threshold: u32,
    /// Automatic gain: lowest gain, in tenths of a dB.
    pub min_gain: i32,
    /// Gain in tenths of a dB; 999999 means maximum available gain.
    pub gain: i32,
    /// Apply a 1 Hz DC filter to the input (`--dcfilter`).
    pub dc_filter: bool,
    /// Where data comes from (`--device-type`).
    pub sdr_type: SdrType,
    /// Centre frequency in Hz (`--freq`).
    pub freq: i32,
    /// Beast serial baud rate override (`--beast-baudrate`); zero keeps the default.
    pub beast_baudrate: i32,
    /// Beast serial device path (`--beast-serial`).
    pub beast_serial: Option<Vec<u8>>,
    /// Enable the bias tee (`--enable-biastee`).
    pub biastee: bool,
    /// The `ifile` handler's settings.
    pub ifile: IfileConfig,
    /// The Beast and GNS HULC handler's settings.
    pub beast: BeastConfig,
}

impl DeviceConfig {
    /// The value `configSetDefaults` leaves in every field of this section.
    pub(super) fn defaults() -> Self {
        Self {
            sdr_buf_size: 128 * 1024,
            sdr_buf_samples: 0,
            dev_name: None,
            auto_gain: false,
            gain_quiet: false,
            gain_startup: 0,
            gain_arg: None,
            loud_threshold: 0,
            noise_low_threshold: 0,
            noise_high_threshold: 0,
            min_gain: 0,
            gain: 999_999,
            dc_filter: false,
            sdr_type: SdrType::None,
            freq: 1_090_000_000,
            beast_baudrate: 0,
            beast_serial: Some(b"/dev/ttyUSB0".to_vec()),
            biastee: false,
            ifile: IfileConfig::defaults(),
            beast: BeastConfig::defaults(),
        }
    }
}
