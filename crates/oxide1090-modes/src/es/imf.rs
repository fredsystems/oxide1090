// Copyright (C) 2026 Fred Clausen
// SPDX-License-Identifier: GPL-3.0-or-later
//
// Derived from readsb's mode_s.c (`setIMF`, and `MODES_NON_ICAO_ADDRESS` from readsb.h), which carries:
//
// Part of readsb, a Mode-S/ADSB/TIS message decoder.
//
// mode_s.c: Mode S message decoding.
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
// All rights reserved. (BSD-style terms, as in mode_s.c.)

//! Non-ICAO addresses: the IMF (ICAO/Mode A flag) handling of DF18 and
//! TIS-B/ADS-R extended squitters.

use oxide1090_modes_message::{AddrType, ModesMessage};

/// `MODES_NON_ICAO_ADDRESS` (readsb.h:300): set on addresses to indicate they
/// are not ICAO addresses.
pub(crate) const NON_ICAO_ADDRESS: u32 = 1 << 24;

/// Whether a decoder looks at the IMF bit of its message (C's `check_imf`
/// parameter).
///
/// Only DF18 messages of control field 2 (fine TIS-B) and 6 (ADS-R) carry an
/// IMF bit in the extended squitter; for every other message the same ME bit
/// has another meaning.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ImfCheck {
    /// `check_imf` is zero: the bit is not an IMF.
    Skip,
    /// `check_imf` is non-zero: the bit is an IMF, and `setIMF` applies.
    Check,
}

/// Marks the message's address as non-ICAO and moves its address type to the
/// matching non-ICAO type (`setIMF`).
pub(super) const fn set_imf(mm: &mut ModesMessage) {
    mm.addr |= NON_ICAO_ADDRESS;
    match mm.addrtype {
        AddrType::AdsbIcao | AddrType::AdsbIcaoNt => {
            // Shouldn't happen, but let's try to handle it
            mm.addrtype = AddrType::AdsbOther;
        }
        AddrType::TisbIcao => mm.addrtype = AddrType::TisbTrackfile,
        AddrType::AdsrIcao => mm.addrtype = AddrType::AdsrOther,
        _ => {} // Nothing.
    }
}

#[cfg(test)]
mod tests {
    use oxide1090_modes_message::{AddrType, ModesMessage};

    use super::{NON_ICAO_ADDRESS, set_imf};

    fn with_type(addrtype: AddrType) -> ModesMessage {
        ModesMessage {
            addr: 0x0012_3456,
            addrtype,
            ..ModesMessage::default()
        }
    }

    #[test]
    fn the_address_always_gets_the_non_icao_flag() {
        for addrtype in [
            AddrType::AdsbIcao,
            AddrType::TisbIcao,
            AddrType::Jaero,
            AddrType::Unknown,
        ] {
            let mut mm = with_type(addrtype);
            set_imf(&mut mm);
            assert_eq!(mm.addr, 0x0112_3456, "{addrtype:?}");
        }
        assert_eq!(NON_ICAO_ADDRESS, 0x0100_0000);
    }

    #[test]
    fn icao_types_become_their_non_icao_counterparts() {
        for (from, to) in [
            (AddrType::AdsbIcao, AddrType::AdsbOther),
            (AddrType::AdsbIcaoNt, AddrType::AdsbOther),
            (AddrType::TisbIcao, AddrType::TisbTrackfile),
            (AddrType::AdsrIcao, AddrType::AdsrOther),
        ] {
            let mut mm = with_type(from);
            set_imf(&mut mm);
            assert_eq!(mm.addrtype, to, "{from:?}");
        }
    }

    #[test]
    fn other_types_are_left_alone() {
        for addrtype in [
            AddrType::Jaero,
            AddrType::Mlat,
            AddrType::Other,
            AddrType::ModeS,
            AddrType::AdsbOther,
            AddrType::AdsrOther,
            AddrType::TisbTrackfile,
            AddrType::TisbOther,
            AddrType::ModeA,
            AddrType::Unknown,
        ] {
            let mut mm = with_type(addrtype);
            set_imf(&mut mm);
            assert_eq!(mm.addrtype, addrtype);
        }
    }
}
