// Copyright (C) 2026 Fred Clausen
// SPDX-License-Identifier: GPL-3.0-or-later
//
// Derived from readsb's aircraft.h (`addrHash`) and fasthash.c / fasthash.h
// (`mix_fasthash`). aircraft.h carries no notice of its own beyond the
// project's; fasthash.c and fasthash.h carry:
//
// The MIT License
//
// Copyright (C) 2012 Zilong Tan (eric.zltan@gmail.com)
//
// Permission is hereby granted, free of charge, to any person
// obtaining a copy of this software and associated documentation
// files (the "Software"), to deal in the Software without
// restriction, including without limitation the rights to use, copy,
// modify, merge, publish, distribute, sublicense, and/or sell copies
// of the Software, and to permit persons to whom the Software is
// furnished to do so, subject to the following conditions:
//
// The above copyright notice and this permission notice shall be
// included in all copies or substantial portions of the Software.
//
// THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND,
// EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF
// MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND
// NONINFRINGEMENT. IN NO EVENT SHALL THE AUTHORS OR COPYRIGHT HOLDERS
// BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER IN AN
// ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM, OUT OF OR IN
// CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
// SOFTWARE.

//! The ICAO address hash (`addrHash`) that picks a filter table's first probe slot.

use oxide1090_conv::ConvUtil;

const M: u64 = 0x8803_55f2_1e6d_1965;
const SEED: u64 = 0x3073_2349_f781_0465;
const MIX_MULTIPLIER: u64 = 0x2127_599b_f432_5c37;

/// fasthash's `mix_fasthash` compression function.
const fn mix(mut h: u64) -> u64 {
    h ^= h >> 23;
    h = h.wrapping_mul(MIX_MULTIPLIER);
    h ^ (h >> 47)
}

/// `addrHash(addr, bits)`: the first-probe slot of `addr` in a table of
/// `2^bits` buckets. `bits` must be at most 32 for the result to be
/// meaningful; the filter only ever passes 8 through 20.
pub(crate) fn addr_hash(addr: u32, bits: u32) -> u32 {
    let mut h = SEED ^ M.wrapping_mul(4);
    h ^= mix(u64::from(addr));
    h = h.wrapping_mul(M);
    h = mix(h);

    // Collapse to the required bit width while retaining as much info as
    // possible.
    let mut res = h ^ (h >> 32);
    if bits < 16 {
        res ^= res >> 16;
    }
    res ^= res.checked_shr(bits).unwrap_or(0);

    let mask = 1_u64.checked_shl(bits).unwrap_or(0).wrapping_sub(1);
    (res & mask).value_as::<u32>().unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::addr_hash;

    /// Known answers captured from the C reference's `addrHash` (readsb
    /// 6a8287d, audit 03b `kat.txt`): each address with the hash for bits 8
    /// through 20.
    const KNOWN_ANSWERS: [(u32, [u32; 13]); 8] = [
        (
            0x0000_0000,
            [
                0x70, 0x79, 0x37d, 0xff, 0x93e, 0x5de, 0xbae, 0xc96, 0xe7e, 0xbf90, 0xe767,
                0x4cb1c, 0x8dd21,
            ],
        ),
        (
            0x0000_0001,
            [
                0xf5, 0xe3, 0x68, 0x42d, 0x40f, 0x1c1e, 0x816, 0x7212, 0x1bee, 0x15734, 0xf159,
                0x6226f, 0x54bf4,
            ],
        ),
        (
            0x0012_3456,
            [
                0x2f, 0x176, 0x2da, 0x60c, 0xe67, 0x652, 0xa48, 0x3c45, 0x91be, 0x880, 0x2c41f,
                0x1a250, 0x61177,
            ],
        ),
        (
            0x0048_40d6,
            [
                0x3f, 0xc9, 0x3b2, 0x10f, 0x251, 0x7fe, 0x3529, 0xc42, 0xa49b, 0x60b1, 0x2a4,
                0x33ae, 0x62b2b,
            ],
        ),
        (
            0x00ab_cdef,
            [
                0xf6, 0x12, 0x160, 0x4d9, 0xa05, 0x96b, 0xdc, 0x6407, 0x47b1, 0x1c7e, 0x2b199,
                0xe76a, 0xfcc13,
            ],
        ),
        (
            0x00ff_ffff,
            [
                0xfa, 0x1e2, 0x6e, 0x4a8, 0x2cb, 0x19fa, 0x3462, 0x2ae, 0x10ea, 0x10c12, 0x826e,
                0x64550, 0x726cf,
            ],
        ),
        (
            0x0100_0000,
            [
                0xdd, 0x54, 0x290, 0x6f2, 0xac3, 0xcdb, 0x1fd7, 0x2651, 0xf12c, 0x4c25, 0x212a1,
                0x3de3, 0x52a42,
            ],
        ),
        (
            0xffff_ffff,
            [
                0x16, 0x69, 0x2d6, 0x489, 0x9a6, 0x1b31, 0x27a, 0x3edf, 0x5543, 0x127d9, 0x9e94,
                0x4232, 0xe2c61,
            ],
        ),
    ];

    #[test]
    fn matches_the_c_reference_known_answers() {
        for (addr, expected) in KNOWN_ANSWERS {
            for (bits, want) in (8..=20).zip(expected) {
                assert_eq!(
                    addr_hash(addr, bits),
                    want,
                    "addr {addr:#010x} at {bits} bits"
                );
            }
        }
    }

    #[test]
    fn result_fits_the_requested_width() {
        for addr in [0, 1, 0x00ab_cdef, 0xffff_ffff] {
            for bits in 8..=20 {
                assert!(addr_hash(addr, bits) < (1 << bits));
            }
        }
    }
}
