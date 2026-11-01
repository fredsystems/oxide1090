// Copyright (C) 2026 Fred Clausen
// SPDX-License-Identifier: GPL-3.0-or-later
//
// Derived from readsb's `readsb.c` (`configSetDefaults`, `configAfterParse`) at the
// parity commit 6a8287d7ad275fd3663918c74e6a7c2765b06a7e. The notices of the
// original follow.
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

//! The two host facts readsb reads while configuring itself: how many
//! processors it may run on and its soft limit on open files.
//!
//! readsb asks the kernel with `sched_getaffinity` (`configAfterParse`,
//! `readsb.c:2637-2652`) and `getrlimit(RLIMIT_NOFILE)` (`configSetDefaults`,
//! `readsb.c:245-266`). oxide1090 forbids `unsafe` and adds no crates, so
//! [`HostLimits::detect`] reads the same facts from `/proc/self/status`
//! (`Cpus_allowed_list`, the mask `sched_getaffinity` returns) and
//! `/proc/self/limits` (`Max open files`, the soft column). The parsing is
//! pure, in [`HostLimits::from_proc`], so tests can supply the values.

use std::fs;

use oxide1090_conv::ConvUtil as _;

/// The soft `RLIMIT_NOFILE` limit as `getrlimit` would report it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RlimitNofile {
    /// The limit could not be read, as when `getrlimit` fails.
    Unavailable,
    /// `RLIM_INFINITY`: the limit is `unlimited`.
    Infinity,
    /// A finite soft limit.
    Limit(u64),
}

/// What the host says about itself, as readsb's configuration reads it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HostLimits {
    /// The processors the process may run on, at least 1:
    /// `CPU_COUNT` of `sched_getaffinity`, or 1 when that fails.
    pub num_procs: i32,
    /// The soft limit on open files.
    pub rlimit_nofile: RlimitNofile,
}

/// The `/proc/self/status` field holding the allowed-processor list.
const CPUS_ALLOWED_KEY: &str = "Cpus_allowed_list:";

/// The `/proc/self/limits` row holding the open-file limit.
const MAX_OPEN_FILES_KEY: &str = "Max open files";

impl HostLimits {
    /// Reads the process's own allowed processors and open-file limit.
    ///
    /// A file that cannot be read gives what C does when its system call
    /// fails: one processor, and [`RlimitNofile::Unavailable`].
    #[must_use]
    pub fn detect() -> Self {
        let status = fs::read_to_string("/proc/self/status").ok();
        let limits = fs::read_to_string("/proc/self/limits").ok();
        Self::from_proc(status.as_deref(), limits.as_deref())
    }

    /// Builds the limits from the contents of `/proc/self/status` and
    /// `/proc/self/limits`; `None` stands for a file that could not be read.
    #[must_use]
    pub fn from_proc(status: Option<&str>, limits: Option<&str>) -> Self {
        Self {
            num_procs: status
                .and_then(parse_cpus_allowed_list)
                .map_or(1, |count| count.max(1)),
            rlimit_nofile: limits.map_or(RlimitNofile::Unavailable, parse_max_open_files),
        }
    }
}

/// The number of processors in the `Cpus_allowed_list:` line of a
/// `/proc/<pid>/status` file, or `None` when there is no such line or it is
/// malformed. The list is comma-separated processors and `first-last` ranges.
fn parse_cpus_allowed_list(status: &str) -> Option<i32> {
    let allowed = status
        .lines()
        .find_map(|line| line.strip_prefix(CPUS_ALLOWED_KEY))?
        .trim();
    let mut count: u64 = 0;
    for item in allowed.split(',') {
        let item = item.trim();
        if item.is_empty() {
            continue;
        }
        let in_item = match item.split_once('-') {
            None => {
                item.parse::<u32>().ok()?;
                1
            }
            Some((first, last)) => {
                let first = first.parse::<u32>().ok()?;
                let last = last.parse::<u32>().ok()?;
                if last < first {
                    return None;
                }
                u64::from(last - first) + 1
            }
        };
        count = count.saturating_add(in_item);
    }
    Some(count.value_as::<i32>().unwrap_or(i32::MAX))
}

/// The soft open-file limit in the `Max open files` row of a
/// `/proc/<pid>/limits` file; [`RlimitNofile::Unavailable`] when the row is
/// missing or malformed. `unlimited`, and a value equal to `RLIM_INFINITY`,
/// give [`RlimitNofile::Infinity`].
fn parse_max_open_files(limits: &str) -> RlimitNofile {
    let Some(soft) = limits
        .lines()
        .find_map(|line| line.strip_prefix(MAX_OPEN_FILES_KEY))
        .and_then(|rest| rest.split_whitespace().next())
    else {
        return RlimitNofile::Unavailable;
    };
    if soft == "unlimited" {
        return RlimitNofile::Infinity;
    }
    match soft.parse::<u64>() {
        Ok(u64::MAX) => RlimitNofile::Infinity,
        Ok(limit) => RlimitNofile::Limit(limit),
        Err(_) => RlimitNofile::Unavailable,
    }
}

#[cfg(test)]
mod tests {
    use super::{HostLimits, RlimitNofile, parse_cpus_allowed_list, parse_max_open_files};

    const STATUS: &str = "Name:\treadsb\nUmask:\t0022\nCpus_allowed:\tffffffff\nCpus_allowed_list:\t0-31\nMems_allowed:\t1\n";

    const LIMITS: &str = "Limit                     Soft Limit           Hard Limit           Units     \nMax cpu time              unlimited            unlimited            seconds   \nMax open files            1024                 524288               files     \nMax locked memory         8388608              8388608              bytes     \n";

    #[test]
    fn a_single_range_counts_its_processors() {
        assert_eq!(parse_cpus_allowed_list(STATUS), Some(32));
    }

    #[test]
    fn lists_mix_single_processors_and_ranges() {
        let cases = [
            ("0", 1),
            ("3", 1),
            ("0-0", 1),
            ("0,2-5", 5),
            ("0-3,8-11,16", 9),
            ("1,3,5,7", 4),
            ("0-1023", 1024),
            ("0-3,", 4),
        ];
        for (list, count) in cases {
            let status = format!("Cpus_allowed_list:\t{list}\n");
            assert_eq!(parse_cpus_allowed_list(&status), Some(count), "{list}");
        }
    }

    #[test]
    fn a_missing_or_malformed_list_is_none() {
        assert_eq!(parse_cpus_allowed_list(""), None);
        assert_eq!(parse_cpus_allowed_list("Name:\tx\n"), None);
        for list in ["x", "1-", "-3", "5-2", "1,a", "1-2-3"] {
            let status = format!("Cpus_allowed_list:\t{list}\n");
            assert_eq!(parse_cpus_allowed_list(&status), None, "{list}");
        }
    }

    #[test]
    fn an_empty_list_counts_no_processors() {
        assert_eq!(parse_cpus_allowed_list("Cpus_allowed_list:\t\n"), Some(0));
    }

    #[test]
    fn the_soft_column_of_max_open_files_is_the_limit() {
        assert_eq!(parse_max_open_files(LIMITS), RlimitNofile::Limit(1024));
    }

    #[test]
    fn unlimited_is_infinity() {
        let limits =
            "Max open files            unlimited            unlimited            files     \n";
        assert_eq!(parse_max_open_files(limits), RlimitNofile::Infinity);
        let limits = "Max open files            18446744073709551615 18446744073709551615 files\n";
        assert_eq!(parse_max_open_files(limits), RlimitNofile::Infinity);
    }

    #[test]
    fn a_missing_or_malformed_row_is_unavailable() {
        assert_eq!(parse_max_open_files(""), RlimitNofile::Unavailable);
        assert_eq!(
            parse_max_open_files(
                "Max cpu time              unlimited            unlimited            seconds\n"
            ),
            RlimitNofile::Unavailable
        );
        assert_eq!(
            parse_max_open_files(
                "Max open files            lots                 lots                 files\n"
            ),
            RlimitNofile::Unavailable
        );
        assert_eq!(
            parse_max_open_files("Max open files\n"),
            RlimitNofile::Unavailable
        );
    }

    #[test]
    fn from_proc_combines_both_files() {
        assert_eq!(
            HostLimits::from_proc(Some(STATUS), Some(LIMITS)),
            HostLimits {
                num_procs: 32,
                rlimit_nofile: RlimitNofile::Limit(1024),
            }
        );
    }

    #[test]
    fn unreadable_files_give_c_fallbacks() {
        assert_eq!(
            HostLimits::from_proc(None, None),
            HostLimits {
                num_procs: 1,
                rlimit_nofile: RlimitNofile::Unavailable,
            }
        );
        assert_eq!(HostLimits::from_proc(Some("garbage"), None).num_procs, 1);
    }

    #[test]
    fn an_empty_processor_list_is_raised_to_one() {
        assert_eq!(
            HostLimits::from_proc(Some("Cpus_allowed_list:\t\n"), None).num_procs,
            1
        );
    }

    #[test]
    fn detect_reads_this_process() {
        let limits = HostLimits::detect();
        assert!(limits.num_procs >= 1);
        assert!(matches!(
            limits.rlimit_nofile,
            RlimitNofile::Limit(_) | RlimitNofile::Infinity
        ));
    }
}
