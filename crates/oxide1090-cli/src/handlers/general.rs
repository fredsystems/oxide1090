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

//! The `General options` group of `parse_opt`: every option whose row sits under that header in
//! `help.h` and whose `case` is in `readsb.c`'s `switch` itself (`--device-type` goes through
//! `sdrHandleOption` and waits for 02.9; `--debug` and `--devel` are their own modules).
//!
//! The options are split by what they are:
//!
//! - `switches`: options without an argument;
//! - `settings`: receiver, decoder, and input values;
//! - `filters`: the address filters, `--filter-DF`, and the focus options;
//! - `output`: file, json, globe, heatmap, and state options.

mod filters;
mod output;
mod settings;
mod switches;

use oxide1090_cparse::atoi;

use crate::argp::HandlerResult;
use crate::config::Config;
use crate::console::Console;
use crate::getopt::Getopt;
use crate::key::OptionKey;

/// Applies `key` if it is one of the General options `parse_opt` handles itself; `None` when it is
/// not, leaving everything untouched.
pub(super) fn parse(
    key: OptionKey,
    arg: &[u8],
    config: &mut Config,
    getopt: &mut Getopt,
    console: &mut dyn Console,
) -> Option<HandlerResult> {
    match key {
        OptionKey::Snip => Some(HandlerResult::Snip(atoi(arg))),
        OptionKey::StateInterval => Some(output::state_interval(arg, config, console)),
        _ => (switches::parse(key, config)
            || settings::parse(key, arg, config, console)
            || filters::parse(key, arg, config, getopt, console)
            || output::parse(key, arg, config))
        .then_some(HandlerResult::Continue),
    }
}
