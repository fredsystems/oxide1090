// Copyright (C) 2026 Fred Clausen
// SPDX-License-Identifier: GPL-3.0-or-later
//
// Derived from readsb's `readsb.c` (`parse_opt`), `sdr.c` (`sdrHandleOption`), `sdr_beast.c`
// (`beastHandleOption`), and `sdr_ifile.c` (`ifileHandleOption`) at the parity commit
// 6a8287d7ad275fd3663918c74e6a7c2765b06a7e. The notices of the originals follow.
//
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
// Part of readsb, a Mode-S/ADSB/TIS message decoder.
//
// sdr.c: generic SDR infrastructure
//
// Copyright (c) 2019 Michael Wolf <michael@mictronics.de>
//
// This code is based on a detached fork of dump1090-fa.
//
// Copyright (c) 2016-2017 Oliver Jowett <oliver@mutability.co.uk>
// Copyright (c) 2017 FlightAware LLC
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
// Part of readsb, a Mode-S/ADSB/TIS message decoder.
//
// sdr_beast.c: Mode-S Beast and GNS5894 support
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
//
// Part of readsb, a Mode-S/ADSB/TIS message decoder.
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

//! `--device-type` and the device-specific options that go through `sdrHandleOption`
//! (`readsb.c:2428-2486`, `sdr.c:94-157`, `sdr_beast.c:102-124`, `sdr_ifile.c:82-108`).
//!
//! The default build knows four device types, matched ASCII-case-insensitively in the order of
//! readsb's handler table: `modesbeast`, `gnshulc`, `ifile` and `none`. The types for hardware
//! that is compiled out of the default build (`rtlsdr`, `bladerf`, ...) are unknown names.
//!
//! A device-specific option is only valid after a `--device-type`, and only when it belongs to
//! the selected type's handler: the Beast and GNS HULC options (`--beast-*`) to `modesbeast` and
//! `gnshulc`, the file options (`--ifile`, `--iformat`, `--throttle`) to `ifile`. Choosing a type
//! again later changes the type and nothing else: the settings an earlier handler stored stay as
//! they are (`sdrInitConfig` runs once, before parsing).

use oxide1090_cparse::strtoll;

use crate::argp::HandlerResult;
use crate::config::{Config, IfileFormat, SdrType};
use crate::console::Console;
use crate::handlers::c_conversions::low_i32;
use crate::key::OptionKey;

/// readsb's `sdr_handlers` table for the default build: name and `sdr_type`, in table order.
const DEVICE_TYPES: [(&[u8], SdrType); 4] = [
    (b"modesbeast", SdrType::ModesBeast),
    (b"gnshulc", SdrType::Gns),
    (b"ifile", SdrType::Ifile),
    (b"none", SdrType::None),
];

/// Applies `--device-type` or a device-specific option. Returns `None` when `key` is neither.
pub(super) fn parse(
    key: OptionKey,
    arg: &[u8],
    config: &mut Config,
    console: &mut dyn Console,
) -> Option<HandlerResult> {
    match key {
        OptionKey::DeviceType => Some(device_type(arg, config, console)),
        OptionKey::BeastSerial
        | OptionKey::BeastBaudrate
        | OptionKey::BeastDF1117
        | OptionKey::BeastDF045
        | OptionKey::BeastMlatTimeOff
        | OptionKey::BeastCrcOff
        | OptionKey::BeastFecOff
        | OptionKey::BeastModeAc
        | OptionKey::IfileName
        | OptionKey::IfileFormat
        | OptionKey::IfileThrottle => Some(specific_option(key, arg, config, console)),
        _ => None,
    }
}

/// `OptDeviceType`: selects the type, or lists the types that exist.
fn device_type(arg: &[u8], config: &mut Config, console: &mut dyn Console) -> HandlerResult {
    if let Some((_, sdr_type)) = DEVICE_TYPES
        .iter()
        .find(|(name, _)| name.eq_ignore_ascii_case(arg))
    {
        config.device.sdr_type = *sdr_type;
        return HandlerResult::Continue;
    }
    not_recognized(arg, console);
    let mut message = b"ERROR: Unknown device type:".to_vec();
    message.extend_from_slice(arg);
    message.push(b'\n');
    console.err(&message);
    HandlerResult::Unknown
}

/// The end of `sdrHandleOption` when nothing matched.
fn not_recognized(arg: &[u8], console: &mut dyn Console) {
    let mut message = b"SDR type '".to_vec();
    message.extend_from_slice(arg);
    message.extend_from_slice(b"' not recognized; supported SDR types are:\n");
    for (name, _) in DEVICE_TYPES {
        message.extend_from_slice(b"  ");
        message.extend_from_slice(name);
        message.push(b'\n');
    }
    console.err(&message);
}

/// The `case` group of `parse_opt` that forwards an option to the current device handler.
fn specific_option(
    key: OptionKey,
    arg: &[u8],
    config: &mut Config,
    console: &mut dyn Console,
) -> HandlerResult {
    let accepted = match config.device.sdr_type {
        SdrType::None => {
            console.err(
                b"ERROR: SDR / device type specific options must be specified AFTER the --device-type xyz parameter.\n",
            );
            return HandlerResult::Unknown;
        }
        SdrType::ModesBeast | SdrType::Gns => beast_option(key, arg, config),
        SdrType::Ifile => ifile_option(key, arg, config, console),
        _ => {
            not_recognized(arg, console);
            false
        }
    };
    if accepted {
        HandlerResult::Continue
    } else {
        console.err(
            b"ERROR: Unknown SDR specific option / Mismatch between option and specified device type.\n",
        );
        HandlerResult::Unknown
    }
}

/// `beastHandleOption`, for both the Mode-S Beast and the GNS HULC type.
fn beast_option(key: OptionKey, arg: &[u8], config: &mut Config) -> bool {
    match key {
        OptionKey::BeastSerial => config.device.beast_serial = Some(arg.to_vec()),
        OptionKey::BeastBaudrate => config.device.beast_baudrate = low_i32(strtoll(arg, 10).value),
        OptionKey::BeastDF1117 => config.device.beast.filter_df1117 = true,
        OptionKey::BeastDF045 => config.device.beast.filter_df045 = true,
        OptionKey::BeastMlatTimeOff => config.device.beast.mlat_timestamp = false,
        OptionKey::BeastCrcOff => config.device.beast.crc = false,
        OptionKey::BeastFecOff => config.device.beast.fec = false,
        OptionKey::BeastModeAc => {
            config.device.beast.mode_ac = true;
            config.decode.mode_ac = true;
            config.decode.mode_ac_auto = false;
        }
        _ => return false,
    }
    true
}

/// `ifileHandleOption`.
fn ifile_option(
    key: OptionKey,
    arg: &[u8],
    config: &mut Config,
    console: &mut dyn Console,
) -> bool {
    match key {
        OptionKey::IfileName => {
            config.device.ifile.filename = Some(arg.to_vec());
            config.device.sdr_type = SdrType::Ifile;
        }
        OptionKey::IfileFormat => {
            let Some(format) = input_format(arg) else {
                let mut message = b"Input format '".to_vec();
                message.extend_from_slice(arg);
                message.extend_from_slice(
                    b"' not understood (supported values: UC8, SC16, SC16Q11)\n",
                );
                console.err(&message);
                return false;
            };
            config.device.ifile.input_format = format;
        }
        OptionKey::IfileThrottle => config.device.ifile.throttle = true,
        _ => return false,
    }
    true
}

/// The `--iformat` names, matched ASCII-case-insensitively.
const fn input_format(arg: &[u8]) -> Option<IfileFormat> {
    if arg.eq_ignore_ascii_case(b"uc8") {
        Some(IfileFormat::Uc8)
    } else if arg.eq_ignore_ascii_case(b"sc16") {
        Some(IfileFormat::Sc16)
    } else if arg.eq_ignore_ascii_case(b"sc16q11") {
        Some(IfileFormat::Sc16Q11)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::{input_format, parse};
    use crate::argp::HandlerResult;
    use crate::config::{Config, IfileFormat, SdrType};
    use crate::console::BufferConsole;
    use crate::host::HostLimits;
    use crate::key::OptionKey;
    use crate::personality::Personality;

    fn run(steps: &[(OptionKey, &str)]) -> (Vec<HandlerResult>, Config, Vec<u8>) {
        let mut console = BufferConsole::default();
        let mut config = Config::defaults(Personality::Readsb, &HostLimits::detect(), &mut console);
        let results = steps
            .iter()
            .map(|(key, arg)| {
                parse(*key, arg.as_bytes(), &mut config, &mut console)
                    .unwrap_or(HandlerResult::Unknown)
            })
            .collect();
        (results, config, console.err)
    }

    #[test]
    fn other_keys_are_not_device_options() {
        let (results, _, _) = run(&[(OptionKey::Net, "")]);
        assert_eq!(results, vec![HandlerResult::Unknown]);
        let mut console = BufferConsole::default();
        let mut config = Config::defaults(Personality::Readsb, &HostLimits::detect(), &mut console);
        assert_eq!(parse(OptionKey::Net, b"", &mut config, &mut console), None);
    }

    #[test]
    fn device_types_match_without_regard_to_case() {
        for (name, expected) in [
            ("modesbeast", SdrType::ModesBeast),
            ("ModesBeast", SdrType::ModesBeast),
            ("GNSHULC", SdrType::Gns),
            ("iFile", SdrType::Ifile),
            ("NONE", SdrType::None),
        ] {
            let (results, config, err) = run(&[(OptionKey::DeviceType, name)]);
            assert_eq!(results, vec![HandlerResult::Continue], "{name}");
            assert_eq!(config.device.sdr_type, expected, "{name}");
            assert_eq!(err, b"");
        }
    }

    #[test]
    fn an_unknown_device_type_lists_the_known_ones() {
        let (results, config, err) = run(&[(OptionKey::DeviceType, "rtlsdr")]);
        assert_eq!(results, vec![HandlerResult::Unknown]);
        assert_eq!(config.device.sdr_type, SdrType::None);
        assert_eq!(
            err,
            b"SDR type 'rtlsdr' not recognized; supported SDR types are:\n  modesbeast\n  gnshulc\n  ifile\n  none\nERROR: Unknown device type:rtlsdr\n"
        );
    }

    #[test]
    fn a_device_option_before_the_type_is_an_ordering_error() {
        let (results, config, err) = run(&[(OptionKey::IfileName, "x")]);
        assert_eq!(results, vec![HandlerResult::Unknown]);
        assert_eq!(config.device.ifile.filename, None);
        assert_eq!(
            err,
            b"ERROR: SDR / device type specific options must be specified AFTER the --device-type xyz parameter.\n"
        );
        let (_, _, err) = run(&[
            (OptionKey::DeviceType, "ifile"),
            (OptionKey::DeviceType, "none"),
            (OptionKey::IfileThrottle, ""),
        ]);
        assert!(
            err.starts_with(b"ERROR: SDR / device type specific options must be specified AFTER")
        );
    }

    #[test]
    fn an_option_for_another_type_is_a_mismatch() {
        let mismatch: &[u8] = b"ERROR: Unknown SDR specific option / Mismatch between option and specified device type.\n";
        let (results, config, err) = run(&[
            (OptionKey::DeviceType, "ifile"),
            (OptionKey::BeastSerial, "/dev/x"),
        ]);
        assert_eq!(results.last(), Some(&HandlerResult::Unknown));
        assert_eq!(err, mismatch);
        assert_eq!(config.device.beast_serial, Some(b"/dev/ttyUSB0".to_vec()));
        let (results, _, err) = run(&[
            (OptionKey::DeviceType, "modesbeast"),
            (OptionKey::IfileThrottle, ""),
        ]);
        assert_eq!(results.last(), Some(&HandlerResult::Unknown));
        assert_eq!(err, mismatch);
    }

    #[test]
    fn beast_options_apply_to_both_beast_types() {
        for name in ["modesbeast", "gnshulc"] {
            let (results, config, err) = run(&[
                (OptionKey::DeviceType, name),
                (OptionKey::BeastSerial, "/dev/ttyS1"),
                (OptionKey::BeastBaudrate, "4294967297"),
                (OptionKey::BeastDF1117, ""),
                (OptionKey::BeastDF045, ""),
                (OptionKey::BeastMlatTimeOff, ""),
                (OptionKey::BeastCrcOff, ""),
                (OptionKey::BeastFecOff, ""),
                (OptionKey::BeastModeAc, ""),
            ]);
            assert!(
                results.iter().all(|r| *r == HandlerResult::Continue),
                "{name}"
            );
            assert_eq!(err, b"");
            let device = &config.device;
            assert_eq!(device.beast_serial, Some(b"/dev/ttyS1".to_vec()));
            assert_eq!(device.beast_baudrate, 1);
            assert!(
                device.beast.filter_df1117 && device.beast.filter_df045 && device.beast.mode_ac
            );
            assert!(!device.beast.mlat_timestamp && !device.beast.crc && !device.beast.fec);
            assert!(config.decode.mode_ac);
            assert!(!config.decode.mode_ac_auto);
        }
    }

    #[test]
    fn ifile_options_and_the_format_names() {
        let (results, config, err) = run(&[
            (OptionKey::DeviceType, "ifile"),
            (OptionKey::IfileName, "-"),
            (OptionKey::IfileFormat, "SC16Q11"),
            (OptionKey::IfileThrottle, ""),
        ]);
        assert!(results.iter().all(|r| *r == HandlerResult::Continue));
        assert_eq!(err, b"");
        assert_eq!(config.device.ifile.filename, Some(b"-".to_vec()));
        assert_eq!(config.device.ifile.input_format, IfileFormat::Sc16Q11);
        assert!(config.device.ifile.throttle);
        assert_eq!(input_format(b"Uc8"), Some(IfileFormat::Uc8));
        assert_eq!(input_format(b"sc16"), Some(IfileFormat::Sc16));
        assert_eq!(input_format(b"sc16q1"), None);
        assert_eq!(input_format(b""), None);
    }

    #[test]
    fn a_bad_format_prints_its_message_and_then_the_mismatch_error() {
        let (results, config, err) = run(&[
            (OptionKey::DeviceType, "ifile"),
            (OptionKey::IfileFormat, "bad"),
        ]);
        assert_eq!(results.last(), Some(&HandlerResult::Unknown));
        assert_eq!(config.device.ifile.input_format, IfileFormat::Uc8);
        assert_eq!(
            err,
            b"Input format 'bad' not understood (supported values: UC8, SC16, SC16Q11)\nERROR: Unknown SDR specific option / Mismatch between option and specified device type.\n"
        );
    }

    #[test]
    fn choosing_a_type_again_keeps_the_settings_made_for_the_earlier_one() {
        let (_, config, _) = run(&[
            (OptionKey::DeviceType, "ifile"),
            (OptionKey::IfileName, "a.bin"),
            (OptionKey::DeviceType, "modesbeast"),
        ]);
        assert_eq!(config.device.sdr_type, SdrType::ModesBeast);
        assert_eq!(config.device.ifile.filename, Some(b"a.bin".to_vec()));
    }
}
