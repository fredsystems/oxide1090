// Copyright (C) 2026 Fred Clausen
// SPDX-License-Identifier: GPL-3.0-or-later
//
// Derived from readsb's mode_s.h (`getbit` / `getbits`), which carries:
//
// Part of readsb, a Mode-S/ADSB/TIS message decoder.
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

//! Bit-field extraction from a fixed-size buffer.

use oxide1090_conv::ConvUtil;

use crate::error::BitRangeError;

/// Whether a buffer of `n` bytes holds `last_bit` bits (`last_bit <= 8 * n`).
///
/// Written without a `u32` -> `usize` conversion so it can run in a const
/// block: it counts the bytes `last_bit` needs against the bytes available,
/// and stops after at most `n + 1` steps.
const fn buffer_covers(last_bit: u32, n: usize) -> bool {
    let needed = last_bit.div_ceil(8);
    let mut available = n;
    let mut counted = 0;
    while counted < needed {
        if available == 0 {
            return false;
        }
        available -= 1;
        counted += 1;
    }
    true
}

/// The bit length of a buffer of `n` bytes, saturating at `usize::MAX`.
const fn bit_length(n: usize) -> usize {
    match n.checked_mul(8) {
        Some(bits) => bits,
        None => usize::MAX,
    }
}

/// `u32` -> `usize`, saturating. Every caller has already range-checked its
/// argument, so saturation never happens; it only keeps the helper total.
#[inline]
fn index(value: u32) -> usize {
    value.value_as::<usize>().unwrap_or(usize::MAX)
}

/// Core of `getbit`. `bit` must be in `1..=8 * N`; anything else reads as 0.
#[inline]
fn extract_bit<const N: usize>(data: &[u8; N], bit: u32) -> u8 {
    let bi = bit.saturating_sub(1);
    let byte = data.get(index(bi >> 3)).copied().unwrap_or(0);
    (byte >> (7 - (bi & 7))) & 1
}

/// Core of `getbits`. Requires `1 <= first <= last`, `last - first < 32` and
/// `last <= 8 * N`; anything else yields an unspecified value (never a panic).
///
/// Mirrors the C byte-window approach, but always assembles five bytes
/// (zero-extended past the end of the buffer) so there is no per-width
/// branch: a 32-bit field spans at most five bytes.
#[inline]
fn extract_bits<const N: usize>(data: &[u8; N], first: u32, last: u32) -> u32 {
    let fbi = first.saturating_sub(1);
    let lbi = last.saturating_sub(1);
    let width = last.saturating_sub(first).saturating_add(1);
    let fby = index(fbi >> 3);

    let byte =
        |offset: usize| u64::from(data.get(fby.saturating_add(offset)).copied().unwrap_or(0));
    let window = (byte(0) << 32) | (byte(1) << 24) | (byte(2) << 16) | (byte(3) << 8) | byte(4);

    // `lbi - 8 * fby` is the last bit's offset from the window's MSB (<= 38).
    let shift = 39_u32.saturating_sub(lbi - ((fbi >> 3) << 3));
    let mask = (1_u64 << width.min(32)) - 1;

    let [_, _, _, _, a, b, c, d] = ((window >> shift) & mask).to_be_bytes();
    u32::from_be_bytes([a, b, c, d])
}

/// Extract one bit from a message (`getbit`).
///
/// Bits are numbered from 1, and the first bit is the most significant bit of
/// the first byte, as in the Mode S specifications. `BIT` must be in
/// `1..=8 * N`; a violation is a **compile error** (post-monomorphisation),
/// not a runtime failure.
///
/// # Examples
///
/// ```
/// use oxide1090_bits::getbit;
///
/// let msg = [0b1000_0001, 0x00];
/// assert_eq!(getbit::<1, 2>(&msg), 1);
/// assert_eq!(getbit::<8, 2>(&msg), 1);
/// assert_eq!(getbit::<2, 2>(&msg), 0);
/// ```
#[inline]
#[must_use]
pub fn getbit<const BIT: u32, const N: usize>(data: &[u8; N]) -> u8 {
    const {
        assert!(BIT >= 1, "bit numbers start at 1");
        assert!(buffer_covers(BIT, N), "bit is past the end of the buffer");
    }
    extract_bit(data, BIT)
}

/// Extract bits `FIRST..=LAST` (inclusive) from a message, right-aligned
/// (`getbits`).
///
/// Numbering is as in [`getbit`]. The range must satisfy
/// `1 <= FIRST <= LAST`, `LAST - FIRST < 32` and `LAST <= 8 * N`; a violation
/// is a **compile error** (post-monomorphisation), not a runtime failure.
///
/// # Examples
///
/// ```
/// use oxide1090_bits::getbits;
///
/// // DF17, then the 24-bit ICAO address.
/// let msg = [0x8D, 0x48, 0x40, 0xD6, 0x20, 0x2C, 0xC3, 0x71, 0xC3, 0x2C, 0xE0, 0x57, 0x60, 0x98];
/// assert_eq!(getbits::<1, 5, 14>(&msg), 17);
/// assert_eq!(getbits::<9, 32, 14>(&msg), 0x48_40D6);
/// ```
#[inline]
#[must_use]
pub fn getbits<const FIRST: u32, const LAST: u32, const N: usize>(data: &[u8; N]) -> u32 {
    const {
        assert!(FIRST >= 1, "bit numbers start at 1");
        assert!(FIRST <= LAST, "last bit comes before first bit");
        assert!(LAST - FIRST < 32, "range spans more than 32 bits");
        assert!(
            buffer_covers(LAST, N),
            "range ends past the end of the buffer"
        );
    }
    extract_bits(data, FIRST, LAST)
}

/// Runtime form of [`getbit`], for bit positions that are computed.
///
/// # Errors
///
/// [`BitRangeError::ZeroBit`] if `bit` is 0, or [`BitRangeError::PastEnd`] if
/// `bit` is beyond the end of the buffer.
///
/// # Examples
///
/// ```
/// use oxide1090_bits::{getbit_at, BitRangeError};
///
/// let msg = [0b1000_0000];
/// assert_eq!(getbit_at(&msg, 1), Ok(1));
/// assert_eq!(getbit_at(&msg, 0), Err(BitRangeError::ZeroBit));
/// ```
#[inline]
pub fn getbit_at<const N: usize>(data: &[u8; N], bit: u32) -> Result<u8, BitRangeError> {
    if bit == 0 {
        return Err(BitRangeError::ZeroBit);
    }
    check_end::<N>(bit)?;
    Ok(extract_bit(data, bit))
}

/// Runtime form of [`getbits`], for bit positions that are computed.
///
/// # Errors
///
/// [`BitRangeError::ZeroBit`] if `first` is 0, [`BitRangeError::Reversed`] if
/// `last < first`, [`BitRangeError::TooWide`] if the range spans more than 32
/// bits, or [`BitRangeError::PastEnd`] if `last` is beyond the end of the
/// buffer.
///
/// # Examples
///
/// ```
/// use oxide1090_bits::{getbits_at, BitRangeError};
///
/// let msg = [0xA5, 0x5A];
/// assert_eq!(getbits_at(&msg, 5, 12), Ok(0x55));
/// assert_eq!(
///     getbits_at(&msg, 9, 17),
///     Err(BitRangeError::PastEnd { last: 17, len_bits: 16 })
/// );
/// ```
#[inline]
pub fn getbits_at<const N: usize>(
    data: &[u8; N],
    first: u32,
    last: u32,
) -> Result<u32, BitRangeError> {
    if first == 0 {
        return Err(BitRangeError::ZeroBit);
    }
    if last < first {
        return Err(BitRangeError::Reversed { first, last });
    }
    if last - first >= 32 {
        return Err(BitRangeError::TooWide { first, last });
    }
    check_end::<N>(last)?;
    Ok(extract_bits(data, first, last))
}

/// One comparison against the buffer's bit length, computed at compile time.
/// A `last` that does not fit a `usize` is past the end of any buffer.
#[inline]
fn check_end<const N: usize>(last: u32) -> Result<(), BitRangeError> {
    let len_bits = const { bit_length(N) };
    match usize::try_from(last) {
        Ok(position) if position <= len_bits => Ok(()),
        _ => Err(BitRangeError::PastEnd { last, len_bits }),
    }
}

#[cfg(test)]
mod tests {
    use super::{getbit, getbit_at, getbits, getbits_at};
    use crate::BitRangeError;

    struct XorShift(u64);

    impl XorShift {
        fn next(&mut self) -> u64 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            self.0
        }

        fn frame(&mut self) -> [u8; 14] {
            let mut out = [0_u8; 14];
            for chunk in out.chunks_mut(8) {
                let bytes = self.next().to_le_bytes();
                chunk.copy_from_slice(&bytes[..chunk.len()]);
            }
            out
        }
    }

    fn naive_bit(data: &[u8], bit: u32) -> u8 {
        let bi = usize::try_from(bit - 1).unwrap();
        (data[bi / 8] >> (7 - bi % 8)) & 1
    }

    fn naive_bits(data: &[u8], first: u32, last: u32) -> u32 {
        (first..=last).fold(0, |acc, bit| (acc << 1) | u32::from(naive_bit(data, bit)))
    }

    #[test]
    fn getbits_at_matches_naive_for_every_valid_range() {
        let mut rng = XorShift(0x9E37_79B9_7F4A_7C15);
        let mut checked = 0_u32;
        for _ in 0..200 {
            let frame = rng.frame();
            for first in 1..=112 {
                for last in first..=112_u32.min(first + 31) {
                    assert_eq!(
                        getbits_at(&frame, first, last),
                        Ok(naive_bits(&frame, first, last)),
                        "bits {first}..={last} of {frame:02x?}"
                    );
                    checked += 1;
                }
            }
        }
        assert!(checked > 200 * 3000);
    }

    #[test]
    fn getbit_at_matches_naive_for_every_bit() {
        let mut rng = XorShift(0xDEAD_BEEF_CAFE_F00D);
        for _ in 0..200 {
            let frame = rng.frame();
            for bit in 1..=112 {
                assert_eq!(getbit_at(&frame, bit), Ok(naive_bit(&frame, bit)));
            }
        }
    }

    #[test]
    fn works_on_other_buffer_sizes() {
        let short = [0xA5_u8, 0x5A, 0xFF, 0x00, 0x12, 0x34, 0x56];
        for first in 1..=56 {
            for last in first..=56_u32.min(first + 31) {
                assert_eq!(
                    getbits_at(&short, first, last),
                    Ok(naive_bits(&short, first, last))
                );
            }
        }
        let one = [0b1010_0101_u8];
        assert_eq!(getbits_at(&one, 1, 8), Ok(0xA5));
        assert_eq!(
            getbits_at(&[0_u8; 0], 1, 1).unwrap_err(),
            BitRangeError::PastEnd {
                last: 1,
                len_bits: 0
            }
        );
    }

    #[test]
    fn const_getbits_at_known_positions() {
        let msg = [
            0x8D, 0x48, 0x40, 0xD6, 0x20, 0x2C, 0xC3, 0x71, 0xC3, 0x2C, 0xE0, 0x57, 0x60, 0x98,
        ];
        assert_eq!(getbits::<1, 5, 14>(&msg), 17);
        assert_eq!(getbits::<6, 8, 14>(&msg), 5);
        assert_eq!(getbits::<9, 32, 14>(&msg), 0x48_40D6);
        assert_eq!(getbits::<33, 37, 14>(&msg), 4);
        assert_eq!(getbits::<1, 32, 14>(&msg), 0x8D48_40D6);
        assert_eq!(getbits::<5, 36, 14>(&msg), 0xD484_0D62);
        assert_eq!(getbits::<1, 1, 14>(&msg), 1);
        assert_eq!(getbits::<112, 112, 14>(&msg), 0);
        assert_eq!(getbits::<81, 112, 14>(&msg), 0xE057_6098);
        assert_eq!(getbit::<1, 14>(&msg), 1);
        assert_eq!(getbit::<2, 14>(&msg), 0);
        assert_eq!(getbit::<8, 14>(&msg), 1);
        assert_eq!(getbit::<112, 14>(&msg), 0);
        assert_eq!(getbit::<105, 14>(&msg), 1);
        assert_eq!(getbit::<106, 14>(&msg), 0);
    }

    #[test]
    fn const_forms_agree_with_runtime_forms() {
        let mut rng = XorShift(0x0123_4567_89AB_CDEF);
        for _ in 0..200 {
            let f = rng.frame();
            assert_eq!(getbits::<1, 5, 14>(&f), naive_bits(&f, 1, 5));
            assert_eq!(getbits::<9, 32, 14>(&f), naive_bits(&f, 9, 32));
            assert_eq!(getbits::<20, 51, 14>(&f), naive_bits(&f, 20, 51));
            assert_eq!(getbit::<57, 14>(&f), naive_bit(&f, 57));
        }
    }

    #[test]
    fn every_error_variant() {
        let msg = [0_u8; 14];
        assert_eq!(getbit_at(&msg, 0), Err(BitRangeError::ZeroBit));
        assert_eq!(getbits_at(&msg, 0, 5), Err(BitRangeError::ZeroBit));
        assert_eq!(
            getbits_at(&msg, 9, 8),
            Err(BitRangeError::Reversed { first: 9, last: 8 })
        );
        assert_eq!(
            getbits_at(&msg, 1, 33),
            Err(BitRangeError::TooWide { first: 1, last: 33 })
        );
        assert_eq!(
            getbit_at(&msg, 113),
            Err(BitRangeError::PastEnd {
                last: 113,
                len_bits: 112
            })
        );
        assert_eq!(
            getbits_at(&msg, 100, 113),
            Err(BitRangeError::PastEnd {
                last: 113,
                len_bits: 112
            })
        );
        assert_eq!(getbits_at(&msg, 1, 32), Ok(0));
        assert_eq!(getbits_at(&msg, 81, 112), Ok(0));
        assert_eq!(
            getbit_at(&msg, u32::MAX),
            Err(BitRangeError::PastEnd {
                last: u32::MAX,
                len_bits: 112
            })
        );
    }
}
