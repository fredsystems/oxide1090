// Copyright (C) 2026 Fred Clausen
// SPDX-License-Identifier: GPL-3.0-or-later
//
// Derived from readsb's `readsb.c` (`make_net_connector`) at the parity commit
// 6a8287d7ad275fd3663918c74e6a7c2765b06a7e. The notices of the original follow.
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

//! `--net-connector` (`make_net_connector`, `readsb.c:1515-1620`): the connector grammar and its
//! validation.
//!
//! The argument is split on commas the way C's `strsep` does it (empty fields are kept, at most 128
//! tokens). The token `silent_fail` and any token that starts with `uuid=` are recognised wherever
//! they stand and do not use up a positional slot; the other tokens fill, in order, the address, the
//! port, the protocol, the failover address and the failover port. A sixth positional token is
//! ignored. C's tokeniser overwrites each comma with a NUL, so the stored `connect_string` is the
//! first token only.
//!
//! Validation runs in a fixed order, each failure printing its own lines and ending the run: all of
//! address, port and protocol present; the protocol among the 23 names the code accepts (the error
//! text lists fewer of them, as in C); the address not empty (C tests the address twice, so an empty
//! port is caught only by the next check); the port, read with `atol`, from 1 to 65536 (65536 is
//! accepted, as in C).
//!
//! # The viewadsb default connector
//!
//! C stashes the default `127.0.0.1,30005,beast_in` connector in slot 0 with the count left at 0,
//! so the first `--net-connector` of a `viewadsb` run overwrites it and a run with none counts it
//! back in after parsing. Here `NetConfig::net_connectors` starts empty for both personalities,
//! and `after_parse` (Task 02.10) pushes the default when it is still empty. The two agree: a user
//! connector replaces the default, and with none the default is the only one. Right after
//! parsing, C's count is 0 exactly when this vector is empty, which is what the differential
//! tests compare.

use oxide1090_cparse::atol;

use crate::argp::HandlerResult;
use crate::config::{Config, NetConnector};
use crate::console::Console;
use crate::handlers::tokenize::tokenize_commas;

/// The protocol names `make_net_connector` accepts (`readsb.c:1577-1599`).
const PROTOCOLS: [&[u8]; 23] = [
    b"beast_out",
    b"beast_reduce_out",
    b"beast_reduce_plus_out",
    b"beast_in",
    b"raw_out",
    b"raw_in",
    b"vrs_out",
    b"sbs_in",
    b"sbs_in_mlat",
    b"sbs_in_jaero",
    b"sbs_in_prio",
    b"sbs_out",
    b"sbs_out_replay",
    b"sbs_out_mlat",
    b"sbs_out_jaero",
    b"sbs_out_prio",
    b"asterix_out",
    b"asterix_in",
    b"json_out",
    b"feedmap_out",
    b"gpsd_in",
    b"uat_in",
    b"planefinder_in",
];

/// The second line of the format and empty-address errors.
const SYNTAX_LINE: &[u8] = b"Correct syntax: --net-connector=ip,port,protocol\n";

/// The `Supported protocols:` text of the unknown-protocol error (`readsb.c:1602-1607`). It leaves
/// out `sbs_in_prio` and `feedmap_out`, which are accepted, as C's does.
const SUPPORTED_PROTOCOLS: &[u8] = b"Supported protocols: beast_out, beast_in, beast_reduce_out, beast_reduce_plus_out, raw_out, raw_in, \n\
sbs_out, sbs_out_replay, sbs_out_mlat, sbs_out_jaero, \n\
sbs_in, sbs_in_mlat, sbs_in_jaero, \n\
sbs_out_prio, asterix_out, asterix_in, \n\
vrs_out, json_out, gpsd_in, uat_in, \n\
planefinder_in\n";

/// The highest port `make_net_connector` accepts (`1 << 16`).
const PORT_MAX: i64 = 1 << 16;

/// `parse_opt`'s `OptNetConnector` case: appends the connector, or reports why it is not valid.
pub(super) fn parse(arg: &[u8], config: &mut Config, console: &mut dyn Console) -> HandlerResult {
    let connector = build(arg);
    let verdict = validate(&connector, arg);
    config.net.net_connectors.push(connector);
    match verdict {
        Ok(()) => HandlerResult::Continue,
        Err(message) => {
            console.err(&message);
            HandlerResult::Unknown
        }
    }
}

/// Splits `arg` into the connector's fields.
fn build(arg: &[u8]) -> NetConnector {
    let tokens = tokenize_commas(arg);
    let mut connector = NetConnector {
        connect_string: Some(tokens.first().map_or_else(Vec::new, |token| token.to_vec())),
        address: None,
        address0: None,
        address1: None,
        port: None,
        port0: None,
        port1: None,
        protocol: None,
        uuid: None,
        silent_fail: false,
    };
    let mut slot = 0_usize;
    for token in tokens {
        if token == b"silent_fail" {
            connector.silent_fail = true;
        } else if let Some(uuid) = token.strip_prefix(b"uuid=") {
            connector.uuid = Some(uuid.to_vec());
        } else {
            let value = Some(token.to_vec());
            match slot {
                0 => {
                    connector.address.clone_from(&value);
                    connector.address0 = value;
                }
                1 => {
                    connector.port.clone_from(&value);
                    connector.port0 = value;
                }
                2 => connector.protocol = value,
                3 => connector.address1 = value,
                4 => connector.port1 = value,
                _ => {}
            }
            slot += 1;
        }
    }
    connector
}

/// The checks of `make_net_connector`, in C's order. `Err` holds everything C writes to stderr.
fn validate(connector: &NetConnector, arg: &[u8]) -> Result<(), Vec<u8>> {
    let (Some(address), Some(port), Some(protocol)) = (
        connector.address.as_deref(),
        connector.port.as_deref(),
        connector.protocol.as_deref(),
    ) else {
        let mut message = b"--net-connector: Wrong format: ".to_vec();
        message.extend_from_slice(arg);
        message.push(b'\n');
        message.extend_from_slice(SYNTAX_LINE);
        return Err(message);
    };
    if !PROTOCOLS.contains(&protocol) {
        let mut message = b"--net-connector: Unknown protocol: ".to_vec();
        message.extend_from_slice(protocol);
        message.push(b'\n');
        message.extend_from_slice(SUPPORTED_PROTOCOLS);
        return Err(message);
    }
    if address.is_empty() {
        let mut message = b"--net-connector: ip and port can't be empty!\n".to_vec();
        message.extend_from_slice(SYNTAX_LINE);
        return Err(message);
    }
    let number = atol(port);
    if !(1..=PORT_MAX).contains(&number) {
        return Err(b"--net-connector: port must be in range 1 to 65536\n".to_vec());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{PROTOCOLS, build, parse};
    use crate::argp::HandlerResult;
    use crate::config::Config;
    use crate::console::BufferConsole;
    use crate::host::HostLimits;
    use crate::personality::Personality;

    fn run(arg: &[u8]) -> (HandlerResult, Config, Vec<u8>) {
        let mut console = BufferConsole::default();
        let mut config = Config::defaults(Personality::Readsb, &HostLimits::detect(), &mut console);
        let result = parse(arg, &mut config, &mut console);
        (result, config, console.err)
    }

    #[test]
    fn the_protocol_list_has_23_distinct_names() {
        let mut names = PROTOCOLS.to_vec();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), 23);
    }

    #[test]
    fn positional_tokens_fill_the_five_slots_and_the_rest_is_ignored() {
        let connector = build(b"a,1,beast_in,b,2,extra,more");
        assert_eq!(connector.connect_string, Some(b"a".to_vec()));
        assert_eq!(connector.address, Some(b"a".to_vec()));
        assert_eq!(connector.address0, Some(b"a".to_vec()));
        assert_eq!(connector.port, Some(b"1".to_vec()));
        assert_eq!(connector.port0, Some(b"1".to_vec()));
        assert_eq!(connector.protocol, Some(b"beast_in".to_vec()));
        assert_eq!(connector.address1, Some(b"b".to_vec()));
        assert_eq!(connector.port1, Some(b"2".to_vec()));
    }

    #[test]
    fn silent_fail_and_uuid_float_without_using_a_slot() {
        let connector = build(b"silent_fail,a,uuid=u-1,1,silent_fail,beast_in");
        assert!(connector.silent_fail);
        assert_eq!(connector.uuid, Some(b"u-1".to_vec()));
        assert_eq!(connector.address, Some(b"a".to_vec()));
        assert_eq!(connector.port, Some(b"1".to_vec()));
        assert_eq!(connector.protocol, Some(b"beast_in".to_vec()));
        assert_eq!(connector.connect_string, Some(b"silent_fail".to_vec()));
    }

    #[test]
    fn an_empty_uuid_value_is_kept_and_the_last_uuid_wins() {
        assert_eq!(build(b"uuid=").uuid, Some(Vec::new()));
        assert_eq!(build(b"uuid=a,uuid=b").uuid, Some(b"b".to_vec()));
    }

    #[test]
    fn a_valid_connector_is_appended() {
        let (result, config, err) = run(b"127.0.0.1,30005,beast_in");
        assert_eq!(result, HandlerResult::Continue);
        assert_eq!(err, b"");
        assert_eq!(config.net.net_connectors.len(), 1);
        let (_, config, _) = run(b"1.2.3.4,65536,raw_out");
        assert_eq!(config.net.net_connectors.len(), 1);
    }

    #[test]
    fn too_few_slots_is_a_format_error() {
        let (result, _, err) = run(b"a,1");
        assert_eq!(result, HandlerResult::Unknown);
        assert_eq!(
            err,
            b"--net-connector: Wrong format: a,1\nCorrect syntax: --net-connector=ip,port,protocol\n"
        );
        let (_, _, err) = run(b"");
        assert!(err.starts_with(b"--net-connector: Wrong format: \n"));
    }

    #[test]
    fn an_unknown_protocol_prints_the_narrower_list() {
        let (result, _, err) = run(b"a,1,uat_replay_out");
        assert_eq!(result, HandlerResult::Unknown);
        let text = String::from_utf8_lossy(&err);
        assert!(text.starts_with("--net-connector: Unknown protocol: uat_replay_out\nSupported protocols: beast_out, beast_in,"));
        assert!(text.ends_with("planefinder_in\n"));
        assert!(!text.contains("feedmap_out"));
    }

    #[test]
    fn an_empty_address_is_rejected_before_the_port_is_looked_at() {
        let (_, _, err) = run(b",0,beast_in");
        assert_eq!(
            err,
            b"--net-connector: ip and port can't be empty!\nCorrect syntax: --net-connector=ip,port,protocol\n"
        );
    }

    #[test]
    fn the_port_range_is_one_to_65536() {
        for port in ["1", "65535", "65536", "80abc", " 7"] {
            let arg = format!("a,{port},beast_in");
            let (result, _, err) = run(arg.as_bytes());
            assert_eq!(result, HandlerResult::Continue, "{port}");
            assert_eq!(err, b"");
        }
        for port in ["0", "65537", "abc", "", "-1"] {
            let arg = format!("a,{port},beast_in");
            let (result, _, err) = run(arg.as_bytes());
            assert_eq!(result, HandlerResult::Unknown, "{port}");
            assert_eq!(err, b"--net-connector: port must be in range 1 to 65536\n");
        }
    }
}
