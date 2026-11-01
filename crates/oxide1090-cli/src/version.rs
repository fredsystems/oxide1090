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

//! The version string, and `argv[0]` basename handling.

/// The string `--version` / `-V` prints.
///
/// The format is the reference's (`VERSION_STRING` in `readsb.h`:
/// `<variant> version: <version>`). The C variant is hard-coded to `readsb`
/// whatever the binary is called, and oxide1090 reproduces that; the version
/// is oxide1090's own.
pub const VERSION_STRING: &str =
    concat!("readsb version: ", env!("CARGO_PKG_VERSION"), " oxide1090");

/// The bytes of `argv0` after its last `/` (`cleanarg` in `argp.c`): empty
/// when `argv0` ends in `/`, and all of `argv0` when it contains no `/`.
///
/// `--help` and `--usage` print this as the program name.
#[must_use]
pub fn basename(argv0: &[u8]) -> &[u8] {
    argv0.rsplit(|&byte| byte == b'/').next().unwrap_or(argv0)
}

#[cfg(test)]
mod tests {
    use super::{VERSION_STRING, basename};

    #[test]
    fn version_string_uses_the_reference_format() {
        assert_eq!(VERSION_STRING, "readsb version: 0.1.0 oxide1090");
    }

    #[test]
    fn basename_takes_the_bytes_after_the_last_slash() {
        assert_eq!(basename(b"/usr/bin/viewadsb"), b"viewadsb");
        assert_eq!(basename(b"a/b/c"), b"c");
        assert_eq!(basename(b"/readsb"), b"readsb");
        assert_eq!(basename(b"/home/viewadsb/bin/readsb"), b"readsb");
    }

    #[test]
    fn basename_without_a_slash_is_the_whole_input() {
        assert_eq!(basename(b"readsb"), b"readsb");
        assert_eq!(basename(b""), b"");
    }

    #[test]
    fn basename_is_empty_when_the_input_ends_in_a_slash() {
        assert_eq!(basename(b"a/b/"), b"");
        assert_eq!(basename(b"/"), b"");
    }

    #[test]
    fn basename_accepts_bytes_that_are_not_utf8() {
        assert_eq!(basename(b"\xff/\xfe"), b"\xfe");
    }
}
