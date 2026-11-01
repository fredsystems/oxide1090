// Copyright (C) 2026 Fred Clausen
// SPDX-License-Identifier: GPL-3.0-or-later
//
// Derived from readsb's `readsb.c / readsb.h` at the parity commit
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

//! The two personalities readsb runs as, and the program description each
//! prints at the top of `--help`.
//!
//! `parseCommandLine` (`readsb.c:2494-2576`) decides the personality from
//! `argv[0]` alone: `strstr(argv[0], "viewadsb")` over the whole string,
//! directory part included, case-sensitive.

use crate::table::{OptionRow, READSB_OPTIONS, VIEWADSB_OPTIONS};

/// The substring of `argv[0]` that selects the viewer personality.
const VIEWADSB_MARKER: &[u8] = b"viewadsb";

/// readsb's program description (`doc` in `parseCommandLine`) for the default
/// build on `x86_64`. None of the `ENABLE_*` backends is compiled in, so the
/// `Build options:` line is empty after its single trailing space, and the
/// description ends with that space.
#[cfg(not(target_arch = "aarch64"))]
const READSB_PROG_DOC: &str = "readsb Mode-S/ADSB/TIS Receiver   \nBuild options: ";

/// readsb's program description for the default build on `aarch64`. The
/// Makefile adds `-DSC16Q11_TABLE_BITS=8` there (`Makefile:58-60`), and
/// `parseCommandLine` appends `SC16Q11_TABLE_BITS=8` to the `Build options:`
/// line.
#[cfg(target_arch = "aarch64")]
const READSB_PROG_DOC: &str =
    "readsb Mode-S/ADSB/TIS Receiver   \nBuild options: SC16Q11_TABLE_BITS=8";

/// The viewer's program description, including the reference's `vieadsb`
/// typo and the trailing space after `viewer`.
const VIEWADSB_PROG_DOC: &str = "vieadsb Mode-S/ADSB/TIS commandline viewer \n\nBy default, viewadsb will TCP connect to 127.0.0.1:30005 as a data source.\nTypical readsb / dump1090 installs will provide beast data on port 30005.";

/// Which program readsb behaves as, chosen from `argv[0]`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Personality {
    /// The decoder: the full option table.
    Readsb,
    /// The command-line viewer: a 16-option table and a different
    /// description, selected when `argv[0]` contains `viewadsb`.
    Viewadsb,
}

impl Personality {
    /// The personality `argv0` selects: [`Personality::Viewadsb`] when it
    /// contains `viewadsb` anywhere (C `strstr`: bytes, case-sensitive,
    /// directory part included), otherwise [`Personality::Readsb`]. `argv0`
    /// may be empty.
    #[must_use]
    pub fn from_argv0(argv0: &[u8]) -> Self {
        if argv0
            .windows(VIEWADSB_MARKER.len())
            .any(|window| window == VIEWADSB_MARKER)
        {
            Self::Viewadsb
        } else {
            Self::Readsb
        }
    }

    /// The option table this personality parses and documents.
    #[must_use]
    pub const fn options(self) -> &'static [OptionRow] {
        match self {
            Self::Readsb => READSB_OPTIONS,
            Self::Viewadsb => VIEWADSB_OPTIONS,
        }
    }

    /// The program description printed after the `Usage:` line of `--help`
    /// (`prog_doc` of `struct argp`). The readsb text depends on the target:
    /// see the `Build options:` line.
    #[must_use]
    pub const fn prog_doc(self) -> &'static str {
        match self {
            Self::Readsb => READSB_PROG_DOC,
            Self::Viewadsb => VIEWADSB_PROG_DOC,
        }
    }

    /// The name used in the `<name> starting up.` line (`readsb.c:2568-2572`).
    #[must_use]
    pub const fn starting_up_name(self) -> &'static str {
        match self {
            Self::Readsb => "readsb",
            Self::Viewadsb => "viewadsb",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Personality;

    #[test]
    fn from_argv0_selects_viewadsb_on_a_substring_anywhere() {
        let viewadsb: &[&[u8]] = &[
            b"viewadsb",
            b"/usr/bin/viewadsb",
            b"/usr/bin/oxide1090-viewadsb",
            b"xviewadsby",
            b"/home/viewadsb/bin/readsb",
            b"viewadsbviewadsb",
        ];
        for argv0 in viewadsb {
            assert_eq!(
                Personality::from_argv0(argv0),
                Personality::Viewadsb,
                "{}",
                String::from_utf8_lossy(argv0)
            );
        }
    }

    #[test]
    fn from_argv0_selects_readsb_otherwise() {
        let readsb: &[&[u8]] = &[
            b"",
            b"readsb",
            b"oxide1090",
            b"VIEWADSB",
            b"viewads",
            b"view/adsb",
            b"a/b/",
            b"viewadsX",
        ];
        for argv0 in readsb {
            assert_eq!(
                Personality::from_argv0(argv0),
                Personality::Readsb,
                "{}",
                String::from_utf8_lossy(argv0)
            );
        }
    }

    #[test]
    fn from_argv0_accepts_bytes_that_are_not_utf8() {
        assert_eq!(
            Personality::from_argv0(b"\xff/viewadsb\xfe"),
            Personality::Viewadsb
        );
        assert_eq!(Personality::from_argv0(b"\xff/readsb"), Personality::Readsb);
    }

    #[test]
    fn options_returns_the_table_of_each_personality() {
        assert_eq!(Personality::Readsb.options().len(), 136);
        assert_eq!(Personality::Viewadsb.options().len(), 19);
    }

    #[test]
    fn starting_up_names_match_the_reference() {
        assert_eq!(Personality::Readsb.starting_up_name(), "readsb");
        assert_eq!(Personality::Viewadsb.starting_up_name(), "viewadsb");
    }

    #[cfg(not(target_arch = "aarch64"))]
    #[test]
    fn readsb_prog_doc_is_the_50_byte_x86_64_string() {
        let doc = Personality::Readsb.prog_doc();
        assert_eq!(doc, "readsb Mode-S/ADSB/TIS Receiver   \nBuild options: ");
        assert_eq!(doc.len(), 50);
    }

    #[cfg(target_arch = "aarch64")]
    #[test]
    fn readsb_prog_doc_names_the_sc16q11_table_bits_on_aarch64() {
        assert_eq!(
            Personality::Readsb.prog_doc(),
            "readsb Mode-S/ADSB/TIS Receiver   \nBuild options: SC16Q11_TABLE_BITS=8"
        );
    }

    #[test]
    fn viewadsb_prog_doc_keeps_the_reference_typo() {
        let doc = Personality::Viewadsb.prog_doc();
        assert!(doc.starts_with("vieadsb Mode-S/ADSB/TIS commandline viewer \n\nBy default,"));
        assert!(doc.ends_with("beast data on port 30005."));
    }
}
