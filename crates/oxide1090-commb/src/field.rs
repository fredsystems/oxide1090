// Copyright (C) 2026 Fred Clausen
// SPDX-License-Identifier: GPL-3.0-or-later

//! The `MB` bit-field accessors the decoders share.

use oxide1090_bits::{getbit, getbits};

/// The 56-bit Comm-B field (`mm->MB`).
pub(crate) type Mb = [u8; 7];

/// Bit `BIT` (1-based, MSB first) of the `MB` field as a flag (C `getbit(msg, BIT)`
/// used as a condition).
#[inline]
pub(crate) fn bit<const BIT: u32>(mb: Mb) -> bool {
    getbit::<BIT, 7>(&mb) != 0
}

/// Bits `FIRST..=LAST` (1-based, MSB first) of the `MB` field, right-aligned
/// (C `getbits(msg, FIRST, LAST)`).
#[inline]
pub(crate) fn bits<const FIRST: u32, const LAST: u32>(mb: Mb) -> u32 {
    getbits::<FIRST, LAST, 7>(&mb)
}

/// Test helper: writes `value` into bits `first..=last` of `mb`, MSB first.
#[cfg(test)]
pub(crate) fn put(mb: &mut Mb, first: u32, last: u32, value: u32) {
    let width = last - first + 1;
    for offset in 0..width {
        let position = first - 1 + offset;
        let byte = usize::try_from(position / 8).expect("a bit position fits usize");
        let shift = 7 - position % 8;
        let wanted = (value >> (width - 1 - offset)) & 1;
        mb[byte] = (mb[byte] & !(1 << shift)) | u8::try_from(wanted).expect("one bit") << shift;
    }
}

#[cfg(test)]
mod tests {
    use super::{bit, bits, put};

    #[test]
    fn put_writes_what_bits_reads() {
        let mut mb = [0; 7];
        put(&mut mb, 9, 14, 0x2a);
        put(&mut mb, 25, 56, 0xdead_beef);
        assert_eq!(bits::<9, 14>(mb), 0x2a);
        assert_eq!(bits::<25, 56>(mb), 0xdead_beef);
        assert_eq!(bits::<1, 8>(mb), 0);
        put(&mut mb, 9, 14, 0);
        assert_eq!(bits::<9, 14>(mb), 0);
        assert_eq!(bits::<25, 56>(mb), 0xdead_beef);
    }

    #[test]
    fn bit_numbers_are_one_based_msb_first() {
        let mb = [0b1000_0000, 0, 0, 0, 0, 0, 0b0000_0001];
        assert!(bit::<1>(mb));
        assert!(!bit::<2>(mb));
        assert!(bit::<56>(mb));
    }

    #[test]
    fn bits_are_right_aligned() {
        let mb = [0x20, 0x15, 0x84, 0xf2, 0x34, 0x68, 0x20];
        assert_eq!(bits::<1, 8>(mb), 0x20);
        assert_eq!(bits::<9, 14>(mb), 0x05);
        assert_eq!(bits::<25, 56>(mb), 0xf234_6820);
    }
}
