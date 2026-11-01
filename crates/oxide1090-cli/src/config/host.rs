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

//! The host-derived section of [`Config`](super::Config).
//!
//! Values read from the host: the processor count and the file descriptor
//! budget derived from `RLIMIT_NOFILE`.

use crate::console::Console;
use crate::host::{HostLimits, RlimitNofile};

use oxide1090_conv::ConvUtil as _;

/// The descriptors `configSetDefaults` keeps back for things it does not
/// account for, such as JSON writing.
const RESERVED_FDS: i32 = 32;

/// The fewest descriptors readsb will plan with.
const MIN_FDS: i32 = 64;

/// The `getrlimit` failure message. The error text is glibc's `strerror`
/// for `EINVAL`: a failed read of `/proc/self/limits` stands in for a failed
/// `getrlimit`, whose real `errno` is unknowable here.
const WARN_GETRLIMIT_FAILED: &[u8] = b"WARNING: getrlimit(RLIMIT_NOFILE, &limits) returned the following error: \"Invalid argument\". Assuming bad limit query function, using up to 64 file descriptors \n";

const WARN_LIMIT_TOO_LOW: &[u8] = b"WARNING: getrlimit(RLIMIT_NOFILE, &limits) returned less than 64 fds for readsb to work with. Assuming bad limit query function, using up to 64 file descriptors. Fix RLIMIT!\n";

const WARN_LIMIT_TOO_HIGH: &[u8] = b"WARNING: getrlimit(RLIMIT_NOFILE, &limits) returned more than INT32_MAX ... This is just weird.\n";

/// Host-derived settings. Field names are readsb's C field names in snake case.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostConfig {
    /// Processor count (`sched_getaffinity`); zero until post-parse configuration sets it.
    pub num_procs: i32,
    /// File descriptors available to readsb, derived from `RLIMIT_NOFILE` minus 32.
    pub max_fds: i32,
    /// File descriptors reserved for the HTTP API; set after parsing.
    pub max_fds_api: i32,
    /// File descriptors reserved for networking; set after parsing.
    pub max_fds_net: i32,
}

impl HostConfig {
    /// The value `configSetDefaults` leaves in every field of this section:
    /// `max_fds` is derived from the soft `RLIMIT_NOFILE` limit in `limits`
    /// (readsb.c:245-266), writing C's `WARNING:` lines to `console`, and
    /// everything else is zero. `num_procs` stays zero until post-parse
    /// configuration sets it.
    pub(super) fn defaults(limits: &HostLimits, console: &mut dyn Console) -> Self {
        Self {
            num_procs: 0,
            max_fds: initial_max_fds(limits.rlimit_nofile, console) - RESERVED_FDS,
            max_fds_api: 0,
            max_fds_net: 0,
        }
    }
}

/// `max_fds` before the reserve is subtracted.
fn initial_max_fds(rlimit_nofile: RlimitNofile, console: &mut dyn Console) -> i32 {
    match rlimit_nofile {
        RlimitNofile::Unavailable => {
            console.err(WARN_GETRLIMIT_FAILED);
            MIN_FDS
        }
        RlimitNofile::Limit(limit) if limit < 64 => {
            console.err(WARN_LIMIT_TOO_LOW);
            MIN_FDS
        }
        RlimitNofile::Infinity => i32::MAX,
        RlimitNofile::Limit(limit) => limit.value_as::<i32>().unwrap_or_else(|_| {
            console.err(WARN_LIMIT_TOO_HIGH);
            i32::MAX
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::{HostConfig, WARN_GETRLIMIT_FAILED, WARN_LIMIT_TOO_HIGH, WARN_LIMIT_TOO_LOW};
    use crate::console::BufferConsole;
    use crate::host::{HostLimits, RlimitNofile};

    fn defaults(rlimit_nofile: RlimitNofile) -> (HostConfig, Vec<u8>) {
        let mut console = BufferConsole::default();
        let limits = HostLimits {
            num_procs: 8,
            rlimit_nofile,
        };
        let config = HostConfig::defaults(&limits, &mut console);
        (config, console.err)
    }

    #[test]
    fn an_ordinary_limit_is_reduced_by_the_reserve() {
        let (config, err) = defaults(RlimitNofile::Limit(1024));
        assert_eq!(config.max_fds, 992);
        assert_eq!(err, Vec::<u8>::new());
    }

    #[test]
    fn the_smallest_accepted_limit_leaves_32() {
        let (config, err) = defaults(RlimitNofile::Limit(64));
        assert_eq!(config.max_fds, 32);
        assert_eq!(err, Vec::<u8>::new());
    }

    #[test]
    fn a_limit_below_64_warns_and_plans_with_64() {
        let (config, err) = defaults(RlimitNofile::Limit(63));
        assert_eq!(config.max_fds, 32);
        assert_eq!(err, WARN_LIMIT_TOO_LOW);
        let (config, err) = defaults(RlimitNofile::Limit(0));
        assert_eq!(config.max_fds, 32);
        assert_eq!(err, WARN_LIMIT_TOO_LOW);
    }

    #[test]
    fn an_unlimited_limit_is_int_max_without_a_warning() {
        let (config, err) = defaults(RlimitNofile::Infinity);
        assert_eq!(config.max_fds, i32::MAX - 32);
        assert_eq!(err, Vec::<u8>::new());
    }

    #[test]
    fn the_largest_limit_that_fits_is_accepted_silently() {
        let (config, err) = defaults(RlimitNofile::Limit(u64::from(i32::MAX.unsigned_abs())));
        assert_eq!(config.max_fds, i32::MAX - 32);
        assert_eq!(err, Vec::<u8>::new());
    }

    #[test]
    fn a_limit_above_int_max_warns_and_clamps() {
        let (config, err) = defaults(RlimitNofile::Limit(u64::from(i32::MAX.unsigned_abs()) + 1));
        assert_eq!(config.max_fds, i32::MAX - 32);
        assert_eq!(err, WARN_LIMIT_TOO_HIGH);
    }

    #[test]
    fn an_unavailable_limit_warns_and_plans_with_64() {
        let (config, err) = defaults(RlimitNofile::Unavailable);
        assert_eq!(config.max_fds, 32);
        assert_eq!(err, WARN_GETRLIMIT_FAILED);
    }

    #[test]
    fn the_other_fields_default_to_zero() {
        let (config, _) = defaults(RlimitNofile::Limit(1024));
        assert_eq!(config.num_procs, 0);
        assert_eq!(config.max_fds_api, 0);
        assert_eq!(config.max_fds_net, 0);
    }
}
