// Copyright (C) 2026 Fred Clausen
// SPDX-License-Identifier: GPL-3.0-or-later
//
// Derived from readsb's `readsb.c` (`parse_opt`, `parseLongs`) at the parity commit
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

//! The General options that pick which aircraft or messages to look at: `--show-only`,
//! `--process-only`, `--filter-DF`, and the focus options (`--receiver-focus`, `--cpr-focus`,
//! `--trace-focus`, `--leg-focus`).
//!
//! The address options are `(uint32_t) strtol(arg, NULL, 16)`: base 16 with an optional `0x`, a
//! sign, and no validation, kept to the low 32 bits. Each echoes what it stored to stderr as it is
//! parsed, so a repeated option echoes every time.

use oxide1090_cparse::{strtol, strtoll, strtoul};

use crate::config::Config;
use crate::console::Console;
use crate::getopt::Getopt;
use crate::handlers::c_conversions::low_u32;
use crate::key::OptionKey;

/// How many tokens `parseLongs` is asked for (`dfs_size`).
const DFS_SIZE: usize = 128;

/// The length of `receiver_focus`'s scratch buffer (`char rfocus[16]`).
const RFOCUS_SIZE: usize = 16;

/// Applies `key` if it is a filter or focus option; `false` when it is not.
pub(super) fn parse(
    key: OptionKey,
    arg: &[u8],
    config: &mut Config,
    getopt: &mut Getopt,
    console: &mut dyn Console,
) -> bool {
    match key {
        OptionKey::ShowOnly => show_only(arg, config, console),
        OptionKey::ProcessOnly => process_only(arg, config, console),
        OptionKey::FilterDF => filter_df(arg, config, getopt, console),
        OptionKey::TraceFocus => {
            config.debug.trace_focus = hex_address(arg);
            config.decode.interactive = false;
            echo_address(console, "trace_focus = ", config.debug.trace_focus);
        }
        OptionKey::CprFocus => {
            config.debug.cpr_focus = hex_address(arg);
            config.decode.interactive = false;
            echo_address(console, "cpr_focus = ", config.debug.cpr_focus);
        }
        OptionKey::LegFocus => {
            config.debug.leg_focus = hex_address(arg);
            echo_address(console, "leg_focus = ", config.debug.leg_focus);
        }
        OptionKey::ReceiverFocus => receiver_focus(arg, config, console),
        _ => return false,
    }
    true
}

/// `(uint32_t) strtol(arg, NULL, 16)`.
fn hex_address(arg: &[u8]) -> u32 {
    low_u32(strtol(arg, 16).value)
}

/// `fprintf(stderr, "<label>%06x\n", value)`.
fn echo_address(console: &mut dyn Console, label: &str, value: u32) {
    console.err(format!("{label}{value:06x}\n").as_bytes());
}

/// `--show-only` (`readsb.c:1754-1761`): also turns on `decode_all` and `quiet`, and turns off
/// `interactive`.
fn show_only(arg: &[u8], config: &mut Config, console: &mut dyn Console) {
    config.decode.show_only = hex_address(arg);
    config.decode.decode_all = true;
    config.decode.interactive = false;
    config.decode.quiet = true;
    echo_address(console, "show-only: ", config.decode.show_only);
}

/// `--process-only` (`readsb.c:1750-1753`).
fn process_only(arg: &[u8], config: &mut Config, console: &mut dyn Console) {
    config.decode.process_only = hex_address(arg);
    echo_address(console, "process-only: ", config.decode.process_only);
}

/// `--receiver-focus` (`readsb.c:2180-2194`).
fn receiver_focus(arg: &[u8], config: &mut Config, console: &mut dyn Console) {
    config.debug.receiver_focus = strtoul(&receiver_focus_text(arg), 16).value;
    console.err(format!("receiver_focus = {:016x}\n", config.debug.receiver_focus).as_bytes());
}

/// The text C hands to `strtoull`: the first 16 characters of `arg` with at most one `-` skipped
/// before each, up to the first NUL.
///
/// C copies into `char rfocus[16]` without a terminator. When all 16 slots hold characters,
/// `strtoull` reads on past the array: undefined behaviour that depends on the stack. This stops
/// at 16 characters, which is what a NUL right after the array gives (the plan's decision).
fn receiver_focus_text(arg: &[u8]) -> Vec<u8> {
    let at = |position: usize| arg.get(position).copied().unwrap_or(0);
    let mut text = Vec::with_capacity(RFOCUS_SIZE);
    let mut position = 0_usize;
    for _ in 0..RFOCUS_SIZE {
        if at(position) == b'-' {
            position += 1;
        }
        let byte = at(position);
        if byte == 0 {
            break;
        }
        text.push(byte);
        position += 1;
    }
    text
}

/// `--filter-DF` (`readsb.c:1762-1774`): resets the filter, then ORs in a bit per listed
/// downlink format.
///
/// `parseLongs` splits `arg` in place with `strtok_r`, which writes a NUL over the first comma after
/// the first token. C then prints `arg` and later prints `argv`, and both stop at that NUL, so the
/// element of `argv` the argument came from is truncated there.
fn filter_df(arg: &[u8], config: &mut Config, getopt: &mut Getopt, console: &mut dyn Console) {
    config.decode.filter_df = 1;
    config.decode.filter_df_bitset = filter_bitset(arg);

    let visible = first_token_end(arg).map_or(arg, |end| {
        truncate_argument(getopt, arg.len(), end);
        arg.get(..end).unwrap_or(arg)
    });
    console.err(&[b"filter-DF: ", visible, b"\n"].concat());
}

/// The bitset `parseLongs` and the loop after it build: `1 << dfs[i]` for each accepted token.
///
/// A token is accepted when `strtoll` consumes at least one character (`x` is skipped, `11abc` is
/// 11); at most [`DFS_SIZE`] are taken. A DF is a 5 bit field, so only a value in `0..32`
/// contributes a bit; every other accepted token is counted but sets nothing. (Before readsb
/// `a20dff7` the shift was the `int` `1 << dfs[i]`, which C leaves undefined for a count below 0
/// or above 31, and both supported targets shifted by the count modulo 32.)
fn filter_bitset(arg: &[u8]) -> u32 {
    let mut bitset = 0_u32;
    let mut accepted = 0_usize;
    for token in arg
        .split(|byte| *byte == b',')
        .filter(|token| !token.is_empty())
    {
        if accepted >= DFS_SIZE {
            break;
        }
        let parsed = strtoll(token, 10);
        if parsed.consumed != 0 {
            accepted += 1;
            if (0..32).contains(&parsed.value) {
                bitset |= 1_u32.wrapping_shl(low_u32(parsed.value));
            }
        }
    }
    bitset
}

/// Where `strtok_r(arg, ",", ...)` writes its first NUL: the first comma after the first token.
/// `None` when there is no token at all (empty, or only commas) or the first token runs to the
/// end, so nothing is written.
fn first_token_end(arg: &[u8]) -> Option<usize> {
    let start = arg.iter().position(|byte| *byte != b',')?;
    let length = arg.get(start..)?.iter().position(|byte| *byte == b',')?;
    Some(start + length)
}

/// Cuts the `argv` element that holds the argument at `end` bytes into the argument.
///
/// The argument is the tail of that element (`--filter-DF=11,17`, or the element after
/// `--filter-DF`), `argument_length` bytes long.
fn truncate_argument(getopt: &mut Getopt, argument_length: usize, end: usize) {
    let Some(index) = getopt.last_arg_index() else {
        return;
    };
    let Some(element) = getopt.argv_mut().get_mut(index) else {
        return;
    };
    if let Some(start) = element.len().checked_sub(argument_length) {
        element.truncate(start + end);
    }
}
