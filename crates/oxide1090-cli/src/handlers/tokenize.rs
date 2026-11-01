// Copyright (C) 2026 Fred Clausen
// SPDX-License-Identifier: GPL-3.0-or-later
//
// Derived from readsb's `util.c` (`tokenize`) at the parity commit
// 6a8287d7ad275fd3663918c74e6a7c2765b06a7e. The notices of the original follow.
//
// Part of readsb, a Mode-S/ADSB/TIS message decoder.
//
// util.c: misc utilities
//
// Copyright (c) 2019 Michael Wolf <michael@mictronics.de>
//
// This code is based on a detached fork of dump1090-fa.
//
// Copyright (c) 2015 Oliver Jowett <oliver@mutability.co.uk>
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

//! readsb's `tokenize` (`util.c`): `strsep` over a delimiter set, collecting at most a fixed
//! number of tokens.

/// The most tokens readsb's callers ask for (`int maxTokens = 128`).
pub(super) const MAX_TOKENS: usize = 128;

/// `tokenize(&s, ",", token, 128)`: the comma-separated fields of `input`, at most
/// [`MAX_TOKENS`] of them.
///
/// `strsep` keeps empty fields, so `a,,b` gives `a`, ``, `b`, and `a,` gives `a` and ``. The first
/// token always exists (an empty input gives one empty token); a second token exists exactly when
/// the input holds a comma.
pub(super) fn tokenize_commas(input: &[u8]) -> Vec<&[u8]> {
    input.split(|byte| *byte == b',').take(MAX_TOKENS).collect()
}

#[cfg(test)]
mod tests {
    use super::{MAX_TOKENS, tokenize_commas};

    #[test]
    fn empty_fields_are_kept() {
        assert_eq!(
            tokenize_commas(b"a,,b"),
            vec![&b"a"[..], &b""[..], &b"b"[..]]
        );
        assert_eq!(tokenize_commas(b"a,"), vec![&b"a"[..], &b""[..]]);
        assert_eq!(tokenize_commas(b""), vec![&b""[..]]);
        assert_eq!(tokenize_commas(b"a"), vec![&b"a"[..]]);
    }

    #[test]
    fn at_most_128_tokens_are_produced() {
        let input = vec![b','; 200];
        assert_eq!(tokenize_commas(&input).len(), MAX_TOKENS);
    }
}
