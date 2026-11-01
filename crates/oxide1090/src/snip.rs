// Copyright (C) 2026 Fred Clausen
// SPDX-License-Identifier: GPL-3.0-or-later
//
// Derived from readsb's `readsb.c` at the parity commit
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

//! `--snip` (`snipMode`, `readsb.c:1368-1382`): reads raw IQ samples on stdin and drops every
//! sample pair near the zero level beyond the first `MODES_PREAMBLE_SIZE` of a quiet run, to
//! shrink example capture files.
//!
//! C reads one byte at a time with `getchar`, takes two bytes as an `(i, q)` pair, and stops at the
//! first `EOF` (or read error), so a trailing unpaired byte is dropped. [`Snipper`] is that loop as
//! a state machine over arbitrary chunks, carrying an unpaired byte from one chunk to the next, so
//! the output is the same for any way the input is split.

use std::io::{self, ErrorKind, Read};

use oxide1090_log::out;

/// `MODES_PREAMBLE_SIZE`: `MODES_PREAMBLE_SAMPLES (8 * 2) * sizeof(uint16_t)`.
const PREAMBLE_SIZE: u64 = 32;

/// The zero level of an unsigned 8-bit IQ sample.
const ZERO_LEVEL: i32 = 127;

/// The size of each read from stdin.
const CHUNK_SIZE: usize = 64 * 1024;

/// The state of `snipMode`'s loop.
#[derive(Debug)]
pub(crate) struct Snipper {
    level: i32,
    quiet_run: u64,
    pending: Option<u8>,
}

impl Snipper {
    /// A filter dropping pairs within `level` of the zero level (readsb's `atoi` of the argument).
    pub(crate) const fn new(level: i32) -> Self {
        Self {
            level,
            quiet_run: 0,
            pending: None,
        }
    }

    /// Feeds the next `input` bytes, appending to `output` every byte `snipMode` would `putchar`.
    pub(crate) fn feed(&mut self, input: &[u8], output: &mut Vec<u8>) {
        for &byte in input {
            let Some(i) = self.pending.take() else {
                self.pending = Some(byte);
                continue;
            };
            let q = byte;
            if self.is_quiet(i) && self.is_quiet(q) {
                self.quiet_run = self.quiet_run.wrapping_add(1);
                if self.quiet_run > PREAMBLE_SIZE {
                    continue;
                }
            } else {
                self.quiet_run = 0;
            }
            output.push(i);
            output.push(q);
        }
    }

    /// `abs(sample - 127) < level`.
    fn is_quiet(&self, sample: u8) -> bool {
        (i32::from(sample) - ZERO_LEVEL).abs() < self.level
    }
}

/// Runs the filter over `reader` until `EOF` or a read error (C's `getchar` reports both as
/// `EOF`), handing the surviving bytes to `emit` chunk by chunk.
fn snip_reader(level: i32, mut reader: impl Read, mut emit: impl FnMut(&[u8])) {
    let mut snipper = Snipper::new(level);
    let mut chunk = vec![0_u8; CHUNK_SIZE];
    let mut output = Vec::with_capacity(CHUNK_SIZE);
    loop {
        let read = match reader.read(&mut chunk) {
            Ok(0) => break,
            Ok(read) => read,
            Err(error) if error.kind() == ErrorKind::Interrupted => continue,
            Err(_) => break,
        };
        output.clear();
        snipper.feed(chunk.get(..read).unwrap_or_default(), &mut output);
        emit(&output);
    }
}

/// `snipMode(level)` over the process's stdin and stdout channel.
pub(crate) fn run(level: i32) {
    snip_reader(level, io::stdin().lock(), out::write);
    out::flush();
}

#[cfg(test)]
mod tests {
    use super::{Snipper, snip_reader};
    use std::io::Read;

    fn snip(level: i32, input: &[u8]) -> Vec<u8> {
        let mut output = Vec::new();
        Snipper::new(level).feed(input, &mut output);
        output
    }

    /// `pairs` quiet samples (127, 127) followed by one loud one (0, 255).
    fn quiet_then_loud(pairs: usize) -> Vec<u8> {
        let mut input = [127_u8, 127].repeat(pairs);
        input.extend_from_slice(&[0, 255]);
        input
    }

    #[test]
    fn a_short_quiet_run_passes_through() {
        let input = [0x7f, 0x7f, 0x80, 0x80, 0x00, 0xff];
        assert_eq!(snip(5, &input), input);
    }

    #[test]
    fn a_quiet_run_keeps_only_its_first_preamble_size_pairs() {
        // C: c counts 1..=32 (kept), 33.. (dropped); the loud pair resets c and is kept.
        let output = snip(5, &quiet_then_loud(40));
        let mut expected = [127_u8, 127].repeat(32);
        expected.extend_from_slice(&[0, 255]);
        assert_eq!(output, expected);
    }

    #[test]
    fn exactly_preamble_size_quiet_pairs_are_all_kept() {
        let input = quiet_then_loud(32);
        assert_eq!(snip(5, &input), input);
    }

    #[test]
    fn one_loud_sample_in_a_pair_makes_the_pair_loud() {
        let mut input = [127_u8, 127].repeat(40);
        input.extend_from_slice(&[127, 200]);
        input.extend_from_slice(&[127, 127]);
        // 32 kept, 8 dropped, the (127, 200) pair kept and resetting the run, then (127, 127) kept.
        let mut expected = [127_u8, 127].repeat(32);
        expected.extend_from_slice(&[127, 200, 127, 127]);
        assert_eq!(snip(5, &input), expected);
    }

    #[test]
    fn the_run_resets_after_each_loud_pair() {
        let mut input = quiet_then_loud(40);
        input.extend_from_slice(&[127_u8, 127].repeat(40));
        let mut expected = [127_u8, 127].repeat(32);
        expected.extend_from_slice(&[0, 255]);
        expected.extend_from_slice(&[127_u8, 127].repeat(32));
        assert_eq!(snip(5, &input), expected);
    }

    #[test]
    fn the_threshold_is_exclusive() {
        // abs(i - 127) < 5: 123 and 131 are quiet (4), 122 and 132 are loud (5).
        let quiet = [123_u8, 131].repeat(40);
        assert_eq!(snip(5, &quiet).len(), 64);
        let loud = [122_u8, 131].repeat(40);
        assert_eq!(snip(5, &loud), loud);
        let loud = [123_u8, 132].repeat(40);
        assert_eq!(snip(5, &loud), loud);
    }

    #[test]
    fn a_level_of_zero_or_less_passes_everything() {
        let input = [127_u8, 127].repeat(100);
        assert_eq!(snip(0, &input), input);
        assert_eq!(snip(-3, &input), input);
        assert_eq!(snip(i32::MIN, &input), input);
    }

    #[test]
    fn a_huge_level_snips_everything_after_the_preamble() {
        let input = [0_u8, 255].repeat(40);
        assert_eq!(snip(i32::MAX, &input), [0_u8, 255].repeat(32));
    }

    #[test]
    fn a_trailing_unpaired_byte_is_dropped() {
        assert_eq!(snip(5, &[0, 255, 9]), [0, 255]);
        assert_eq!(snip(5, &[9]), Vec::<u8>::new());
        assert_eq!(snip(5, &[]), Vec::<u8>::new());
    }

    #[test]
    fn the_output_does_not_depend_on_how_the_input_is_split() {
        let mut input = quiet_then_loud(40);
        input.extend_from_slice(&[127_u8, 127].repeat(35));
        input.push(1);
        let whole = snip(5, &input);

        let mut snipper = Snipper::new(5);
        let mut split = Vec::new();
        for byte in &input {
            snipper.feed(std::slice::from_ref(byte), &mut split);
        }
        assert_eq!(split, whole);
    }

    /// A reader that hands out one byte per `read`, and fails with `Interrupted` before the first.
    struct Trickle<'a> {
        data: &'a [u8],
        interrupted: bool,
    }

    impl Read for Trickle<'_> {
        fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
            if !self.interrupted {
                self.interrupted = true;
                return Err(std::io::ErrorKind::Interrupted.into());
            }
            let Some((first, rest)) = self.data.split_first() else {
                return Ok(0);
            };
            let Some(slot) = buf.first_mut() else {
                return Ok(0);
            };
            *slot = *first;
            self.data = rest;
            Ok(1)
        }
    }

    #[test]
    fn the_reader_loop_retries_interrupted_reads_and_pairs_across_reads() {
        let input = quiet_then_loud(40);
        let mut collected = Vec::new();
        snip_reader(
            5,
            Trickle {
                data: &input,
                interrupted: false,
            },
            |bytes| collected.extend_from_slice(bytes),
        );
        assert_eq!(collected, snip(5, &input));
        assert_eq!(collected.len(), 66);
    }
}
