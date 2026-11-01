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

//! Choosing the BDS register a Comm-B payload most plausibly is.

use oxide1090_modes_message::{CommBFormat, ModesMessage};

use crate::store::Store;
use crate::{bds10, bds17, bds20, bds30, bds40, bds44, bds50, bds60, empty};

/// A BDS decoder: scores the payload and, for `Store::Yes`, writes it
/// (C's `CommBDecoderFn`).
type Decoder = fn(&mut ModesMessage, Store) -> i32;

/// How many candidate formats are scored.
const CANDIDATES: usize = 9;

/// The candidates in `comm_b_decoders` order: empty response, BDS 1,0, 2,0,
/// 3,0, 1,7, 4,0, 5,0, 6,0, and 4,4.
const DECODERS: [Decoder; CANDIDATES] = [
    empty::decode,
    bds10::decode,
    bds20::decode,
    bds30::decode,
    bds17::decode,
    bds40::decode,
    bds50::decode,
    bds60::decode,
    bds44::decode,
];

/// Infers the format of the Comm-B payload in `mm.mb` and decodes it into
/// `mm` (readsb's `decodeCommB`). Returns the inferred format, which is also
/// stored in [`ModesMessage::commb_format`].
///
/// - [`CommBFormat::Unknown`] is set first. A message with `dr` non-zero
///   (probably noise: nothing seems to use the multisite broadcast) or with
///   corrected bits is left there.
/// - Otherwise all nine candidate decoders score the payload without storing.
///   The highest score wins; a score of 0 is a rejection and never wins.
/// - Two decoders sharing the top score make the message
///   [`CommBFormat::Ambiguous`] and nothing is decoded. There is no
///   tie-break.
/// - A sole winner runs again to store its fields.
///
/// The decoders read `mm.mb`, `mm.dr`, `mm.correctedbits`, the DF20 altitude
/// (`baro_alt_valid`, `baro_alt`, `baro_alt_unit`; BDS 6,0 only), and
/// `mm.addr` (a debug line only).
pub fn decode_comm_b(mm: &mut ModesMessage) -> CommBFormat {
    mm.commb_format = CommBFormat::Unknown;

    // If DR is set, this message is _probably_ noise
    // as nothing really seems to use the multisite broadcast stuff?
    // Also skip anything that had errors corrected.
    // UM is not checked: decodeModesMessage decodes UM after calling
    // decodeCommB, so mm->UM is always 0 here and the check never acted.
    if mm.dr != 0 || mm.correctedbits > 0 {
        return mm.commb_format;
    }

    // This is a bit hairy as we don't know what the requested register was
    let mut best_score = 0;
    let mut best_decoder: Option<Decoder> = None;
    let mut ambiguous = false;

    for decoder in DECODERS {
        let score = decoder(mm, Store::No);
        if score > best_score {
            best_score = score;
            best_decoder = Some(decoder);
            ambiguous = false;
        } else if score == best_score {
            // A score of 0 equal to the initial best also sets this; it is
            // harmless, since any later positive score clears it and, when
            // none comes, there is no best decoder.
            ambiguous = true;
        }
    }

    if let Some(decoder) = best_decoder {
        if ambiguous {
            mm.commb_format = CommBFormat::Ambiguous;
        } else {
            // decode it
            decoder(mm, Store::Yes);
        }
    }

    mm.commb_format
}

/// Each candidate decoder's score for `mm`, without storing, in
/// `decodeCommB`'s loop order: empty response, BDS 1,0, 2,0, 3,0, 1,7, 4,0,
/// 5,0, 6,0, and 4,4. A score of 0 is a rejection.
///
/// This is a diagnostic view for the differential test against the C
/// reference. Unlike [`decode_comm_b`] it ignores the `dr` and
/// `correctedbits` gate, and each candidate scores its own copy of the
/// message, so `mm` is never written.
#[must_use]
pub fn candidate_scores(mm: &ModesMessage) -> [i32; CANDIDATES] {
    DECODERS.map(|decoder| {
        let mut probe = mm.clone();
        decoder(&mut probe, Store::No)
    })
}

#[cfg(test)]
mod tests {
    use oxide1090_modes_message::{AltitudeUnit, CommBFormat, ModesMessage};

    use super::{candidate_scores, decode_comm_b};
    use crate::field::{Mb, put};

    fn message(mb: Mb) -> ModesMessage {
        ModesMessage {
            mb,
            ..ModesMessage::default()
        }
    }

    #[test]
    fn empty_payload_is_an_empty_response() {
        let mut mm = message([0; 7]);
        assert_eq!(decode_comm_b(&mut mm), CommBFormat::EmptyResponse);
        assert_eq!(mm.commb_format, CommBFormat::EmptyResponse);
        // BDS 4,4 also accepts an all-zero payload, but scores lower.
        assert_eq!(candidate_scores(&mm), [56, 0, 0, 0, 0, 0, 0, 0, 19]);
    }

    #[test]
    fn aircraft_identification_wins_outright() {
        // BDS 2,0: "EXS2MF  ".
        let mut mm = message([0x20, 0x15, 0x84, 0xf2, 0x34, 0x68, 0x20]);
        assert_eq!(decode_comm_b(&mut mm), CommBFormat::AircraftIdent);
        assert!(mm.callsign_valid);
        assert_eq!(&mm.callsign[..8], b"EXS2MF  ");
        assert_eq!(candidate_scores(&mm), [0, 0, 56, 0, 0, 0, 0, 0, 0]);
    }

    #[test]
    fn vertical_intent_wins_outright() {
        let mut mm = message([0x85, 0xe4, 0x2f, 0x31, 0x30, 0x00, 0x00]);
        assert_eq!(decode_comm_b(&mut mm), CommBFormat::VerticalIntent);
        assert!(mm.nav.mcp_altitude_valid);
        assert_eq!(candidate_scores(&mm), [0, 0, 0, 0, 0, 41, 0, 0, 0]);
    }

    #[test]
    fn dr_or_corrected_bits_leave_the_format_unknown() {
        let mut mm = message([0x20, 0x15, 0x84, 0xf2, 0x34, 0x68, 0x20]);
        mm.dr = 1;
        assert_eq!(decode_comm_b(&mut mm), CommBFormat::Unknown);
        assert!(!mm.callsign_valid);
        // The scores are still available.
        assert_eq!(candidate_scores(&mm)[2], 56);

        let mut mm = message([0x20, 0x15, 0x84, 0xf2, 0x34, 0x68, 0x20]);
        mm.correctedbits = 1;
        assert_eq!(decode_comm_b(&mut mm), CommBFormat::Unknown);
    }

    #[test]
    fn decode_resets_a_stale_format() {
        let mut mm = message([0x01, 0, 0, 0, 0, 0, 0]);
        mm.commb_format = CommBFormat::GicbCaps;
        mm.dr = 3;
        assert_eq!(decode_comm_b(&mut mm), CommBFormat::Unknown);
        assert_eq!(mm.commb_format, CommBFormat::Unknown);
    }

    #[test]
    fn a_top_tie_is_ambiguous_and_stores_nothing() {
        // Plausible as both BDS 5,0 and BDS 6,0, each scoring 56 (checked
        // against the C reference).
        let mut mm = message([0x80, 0x9a, 0x59, 0x19, 0x22, 0x04, 0x64]);
        assert_eq!(candidate_scores(&mm), [0, 0, 0, 0, 0, 0, 56, 56, 0]);
        assert_eq!(decode_comm_b(&mut mm), CommBFormat::Ambiguous);
        assert_eq!(mm.commb_format, CommBFormat::Ambiguous);
        assert!(!mm.roll_valid && !mm.heading_valid && !mm.ias_valid);
    }

    #[test]
    fn a_lower_score_than_the_best_does_not_make_a_tie() {
        // The same payload with a 6,0 penalty (baro and inertial rates more
        // than 2,000 ft/min apart): BDS 5,0 wins alone.
        let mut mb = [0x80, 0x9a, 0x59, 0x19, 0x22, 0x04, 0x64];
        put(&mut mb, 37, 45, 0);
        let mut mm = message(mb);
        let scores = candidate_scores(&mm);
        assert_eq!((scores[6], scores[7]), (56, 44));
        assert_eq!(decode_comm_b(&mut mm), CommBFormat::TrackTurn);
        assert!(mm.roll_valid && !mm.ias_valid);
    }

    #[test]
    fn heading_speed_uses_the_df20_altitude() {
        // Checked against the C reference: Mach 0.42 with IAS 252 is
        // consistent only when no DF20 altitude is known.
        let mut mm = message([0x8f, 0x39, 0xf9, 0x1a, 0x7e, 0x27, 0xc4]);
        assert_eq!(candidate_scores(&mm)[7], 56);
        assert_eq!(decode_comm_b(&mut mm), CommBFormat::HeadingSpeed);

        mm.baro_alt_valid = true;
        mm.baro_alt_unit = AltitudeUnit::Feet;
        mm.baro_alt = 30000;
        assert_eq!(candidate_scores(&mm)[7], 44);
    }

    #[test]
    fn candidate_scores_never_write_the_message() {
        let mm = message([0x20, 0x15, 0x84, 0xf2, 0x34, 0x68, 0x20]);
        let before = mm.clone();
        let _ = candidate_scores(&mm);
        assert_eq!(mm, before);
    }
}
