// Copyright (C) 2026 Fred Clausen
// SPDX-License-Identifier: GPL-3.0-or-later
//
// Derived from readsb's comm_b.c, which carries:
//
// Part of readsb, a Mode-S/ADSB/TIS message decoder.
//
// comm_b.c: Comm-B message decoding
//
// Copyright (c) 2019 Michael Wolf <michael@mictronics.de>
//
// This code is based on a detached fork of dump1090-fa.
//
// Copyright (c) 2017 FlightAware, LLC
// Copyright (c) 2017 Oliver Jowett <oliver@mutability.co.uk>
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

//! BDS 1,7: common usage GICB capability report.

use oxide1090_modes_message::{CommBFormat, ModesMessage};

use crate::field::{Mb, bit, bits};
use crate::store::Store;

/// `decodeBDS17`: a bit-pattern heuristic over the capability flags.
///
/// Rejects (0) only when a reserved bit (25-56) is set; otherwise the score
/// can be low or even negative.
pub(crate) fn decode(mm: &mut ModesMessage, storing: Store) -> i32 {
    // reserved bits
    if bits::<25, 56>(mm.mb) != 0 {
        return 0;
    }

    let mb = mm.mb;
    let score = aircraft_identification(mb)
        + unlikely_capabilities(mb)
        + extended_squitter(mb)
        + track_and_speed(mb);

    if storing.is_yes() {
        mm.commb_format = CommBFormat::GicbCaps;
    }

    score
}

/// Bit 7, BDS 2,0 aircraft identification: on almost everything.
fn aircraft_identification(mb: Mb) -> i32 {
    if bit::<7>(mb) { 1 } else { -2 }
}

/// Capabilities that are unlikely to be reported: -2 each.
fn unlikely_capabilities(mb: Mb) -> i32 {
    [
        bit::<10>(mb), // 4,1 next waypoint identifier
        bit::<11>(mb), // 4,2 next waypoint position
        bit::<12>(mb), // 4,3 next waypoint information
        bit::<13>(mb), // 4,4 meterological routine report
        bit::<14>(mb), // 4,4 meterological hazard report
        bit::<20>(mb), // 5,4 waypoint 1
        bit::<21>(mb), // 5,5 waypoint 2
        bit::<22>(mb), // 5,6 waypoint 3
    ]
    .into_iter()
    .fold(0, |score, set| if set { score - 2 } else { score })
}

/// Bits 1-6: extended squitter capability.
fn extended_squitter(mb: Mb) -> i32 {
    let es_flags = [
        bit::<1>(mb),
        bit::<2>(mb),
        bit::<3>(mb),
        bit::<4>(mb),
        bit::<5>(mb),
    ];
    if es_flags.iter().all(|&set| set) {
        // looks like ES capable
        if bit::<6>(mb) {
            // ES EDI
            6
        } else {
            5
        }
    } else if es_flags.iter().all(|&set| !set) && !bit::<6>(mb) {
        // not ES capable
        1
    } else {
        // partial ES support, unlikely
        -12
    }
}

/// Bits 9, 16, and 24: track/turn, heading/speed, and vertical intent.
fn track_and_speed(mb: Mb) -> i32 {
    if bit::<16>(mb) && bit::<24>(mb) {
        // track/turn, heading/speed
        if bit::<9>(mb) {
            // vertical intent
            3
        } else {
            2
        }
    } else if !bit::<16>(mb) && !bit::<24>(mb) && !bit::<9>(mb) {
        // neither
        1
    } else {
        // unlikely
        -6
    }
}

#[cfg(test)]
mod tests {
    use oxide1090_modes_message::{CommBFormat, ModesMessage};

    use super::decode;
    use crate::store::Store;

    fn score(mb: [u8; 7]) -> i32 {
        let mut mm = ModesMessage {
            mb,
            ..ModesMessage::default()
        };
        decode(&mut mm, Store::No)
    }

    #[test]
    fn reserved_bits_reject() {
        assert_eq!(score([0, 0, 0, 0, 0, 0, 1]), 0);
        assert_eq!(score([0, 0, 0, 0x80, 0, 0, 0]), 0);
    }

    #[test]
    fn typical_es_transponder_scores_high() {
        // Bits 1-5 (ES), 7 (BDS 2,0), 16 and 24 (track/turn, heading/speed):
        // +1 (2,0) +5 (ES) +2 (track and speed).
        assert_eq!(score([0xf8 | 0x02, 0x01, 0x01, 0, 0, 0, 0]), 8);
        // Plus bit 6 (EDI) and bit 9 (vertical intent): +1 +1.
        assert_eq!(score([0xfe, 0x81, 0x01, 0, 0, 0, 0]), 10);
    }

    #[test]
    fn empty_capabilities_score_low() {
        // No BDS 2,0 (-2), not ES capable (+1), neither track nor speed (+1).
        assert_eq!(score([0; 7]), 0);
    }

    #[test]
    fn partial_es_support_is_penalised() {
        // Bit 1 only: -2 (no 2,0), -12 (partial ES), +1 (neither).
        assert_eq!(score([0x80, 0, 0, 0, 0, 0, 0]), -13);
    }

    #[test]
    fn unlikely_capabilities_cost_two_each() {
        // Bit 10 (4,1 next waypoint identifier): -2 on top of the empty 0.
        assert_eq!(score([0, 0x40, 0, 0, 0, 0, 0]), -2);
    }

    #[test]
    fn storing_sets_the_format() {
        let mut mm = ModesMessage::default();
        assert_eq!(decode(&mut mm, Store::Yes), 0);
        assert_eq!(mm.commb_format, CommBFormat::GicbCaps);
    }
}
