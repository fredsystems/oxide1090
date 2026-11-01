// Copyright (C) 2026 Fred Clausen
// SPDX-License-Identifier: GPL-3.0-or-later
//
// Derived from readsb's crc.c and crc.h (`initLookupTables`, `modesChecksum`),
// which carry:
//
// Part of readsb, a Mode-S/ADSB/TIS message decoder.
//
// crc.h: Mode S CRC calculation and error correction.
//
// Copyright (c) 2019 Michael Wolf <michael@mictronics.de>
//
// This code is based on a detached fork of dump1090-fa.
//
// Copyright (c) 2014,2015 Oliver Jowett <oliver@mutability.co.uk>

//! The Mode S CRC: the byte lookup table, the message checksum, and the
//! checksum of every single-bit error.

/// Generator polynomial for the Mode S CRC (`MODES_GENERATOR_POLY`).
const GENERATOR_POLY: u32 = 0x00ff_f409;

/// The CRC is 24 bits wide.
const CRC_MASK: u32 = 0x00ff_ffff;

/// Length in bits of a long Mode S message; the width of the single-bit
/// syndrome table.
const LONG_MESSAGE_BITS: usize = 112;

/// CRC values for all single-byte messages, used to speed up the CRC
/// calculation (C's `crc_table`).
///
/// A read-only view of the table `modesChecksum` uses; entry `i` is the CRC
/// of the one-byte message `i`.
pub const CRC_TABLE: [u32; 256] = build_crc_table();

/// The table [`modes_checksum`] reads, as a `static` so every lookup refers
/// to one copy in read-only data rather than materialising the `const`.
static BYTE_TABLE: [u32; 256] = CRC_TABLE;

#[expect(
    clippy::indexing_slicing,
    reason = "const fn: iterators are unavailable, and `i` is bounded by the loop condition; an \
              out-of-bounds index here is a compile error, not a runtime panic"
)]
const fn build_crc_table() -> [u32; 256] {
    let mut table = [0_u32; 256];
    let mut index = 0_usize;
    let mut byte = 0_u32;
    while index < 256 {
        let mut crc = byte << 16;
        let mut round = 0;
        while round < 8 {
            crc = if crc & 0x0080_0000 != 0 {
                (crc << 1) ^ GENERATOR_POLY
            } else {
                crc << 1
            };
            round += 1;
        }
        table[index] = crc & CRC_MASK;
        index += 1;
        byte += 1;
    }
    table
}

/// The length of a Mode S message: 56 bits (short) or 112 bits (long).
///
/// `modesChecksum` accepts any multiple of 8 bits of at least 24, but readsb
/// only ever calls it with these two lengths (`modesMessageLenByType`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MessageBits {
    /// A 56-bit (7-byte) message.
    Short,
    /// A 112-bit (14-byte) message.
    Long,
}

impl MessageBits {
    /// The message length in bits.
    #[inline]
    #[must_use]
    pub const fn bits(self) -> u32 {
        match self {
            Self::Short => 56,
            Self::Long => 112,
        }
    }

    /// The message length in bytes.
    #[inline]
    #[must_use]
    pub const fn bytes(self) -> usize {
        match self {
            Self::Short => 7,
            Self::Long => 14,
        }
    }
}

/// The CRC of the leading bytes of a message, before the final three bytes
/// are folded in.
#[inline]
fn crc_of(data: &[u8]) -> u32 {
    data.iter().fold(0_u32, |rem, &byte| {
        let [_, high, _, _] = rem.to_be_bytes();
        // The index is a `u8`, and the table has 256 entries, so `get` always
        // succeeds and the fallback is never taken.
        let entry = BYTE_TABLE
            .get(usize::from(byte ^ high))
            .copied()
            .unwrap_or(0);
        ((rem << 8) ^ entry) & CRC_MASK
    })
}

/// The syndrome: the CRC of the leading bytes XOR the message's final three
/// bytes (`modesChecksum`'s last line).
#[inline]
const fn fold_tail(rem: u32, tail: [u8; 3]) -> u32 {
    let [a, b, c] = tail;
    rem ^ u32::from_be_bytes([0, a, b, c])
}

/// The Mode S checksum of a message (`modesChecksum`).
///
/// `msg` is always a full 14-byte buffer. For [`MessageBits::Short`] only the
/// first 7 bytes are read and the rest is ignored. Returns the 24-bit
/// syndrome: the CRC of all but the last three bytes XOR those three bytes.
/// Zero means a good DF17/18 message; for the address/parity downlink formats
/// the result is the ICAO address.
#[inline]
#[must_use]
pub fn modes_checksum(msg: &[u8; 14], bits: MessageBits) -> u32 {
    match bits {
        MessageBits::Short => {
            let [data @ .., a, b, c, _, _, _, _, _, _, _] = msg;
            fold_tail(crc_of(data), [*a, *b, *c])
        }
        MessageBits::Long => {
            let [data @ .., a, b, c] = msg;
            fold_tail(crc_of(data), [*a, *b, *c])
        }
    }
}

/// The syndrome of every single-bit error in a 112-bit message (C's
/// `single_bit_syndrome`).
///
/// Entry `i` is [`modes_checksum`] of a long message with only bit `i` set,
/// where bit 0 is the most significant bit of byte 0. A short message's bit
/// `i` has the syndrome at index `i + 56`.
#[must_use]
pub fn single_bit_syndromes() -> [u32; LONG_MESSAGE_BITS] {
    let mut syndromes = [0_u32; LONG_MESSAGE_BITS];
    for (bit, syndrome) in syndromes.iter_mut().enumerate() {
        let mut msg = [0_u8; 14];
        if let Some(byte) = msg.get_mut(bit / 8) {
            *byte ^= 0x80_u8 >> (bit % 8);
        }
        *syndrome = modes_checksum(&msg, MessageBits::Long);
    }
    syndromes
}

#[cfg(test)]
mod tests {
    use super::{CRC_TABLE, MessageBits, modes_checksum, single_bit_syndromes};

    /// An ADS-B identification frame (KLM1023) with a valid CRC.
    const KLM1023: [u8; 14] = [
        0x8d, 0x48, 0x40, 0xd6, 0x20, 0x2c, 0xc3, 0x71, 0xc3, 0x2c, 0xe0, 0x57, 0x60, 0x98,
    ];

    #[test]
    fn message_bits_sizes() {
        assert_eq!(MessageBits::Short.bits(), 56);
        assert_eq!(MessageBits::Long.bits(), 112);
        assert_eq!(MessageBits::Short.bytes(), 7);
        assert_eq!(MessageBits::Long.bytes(), 14);
    }

    #[test]
    fn byte_table_known_entries() {
        assert_eq!(CRC_TABLE.first().copied(), Some(0));
        assert_eq!(CRC_TABLE.get(1).copied(), Some(0x00ff_f409));
        assert_eq!(CRC_TABLE.get(2).copied(), Some(0x0000_1c1b));
        assert_eq!(CRC_TABLE.get(3).copied(), Some(0x00ff_e812));
        assert!(CRC_TABLE.iter().all(|&entry| entry <= 0x00ff_ffff));
    }

    #[test]
    fn valid_long_frame_has_zero_syndrome() {
        assert_eq!(modes_checksum(&KLM1023, MessageBits::Long), 0);
    }

    #[test]
    fn corrupted_frame_has_nonzero_syndrome() {
        let mut msg = KLM1023;
        msg[5] ^= 0x01;
        assert_ne!(modes_checksum(&msg, MessageBits::Long), 0);
    }

    #[test]
    fn short_checksum_ignores_bytes_past_seven() {
        let mut a = KLM1023;
        let mut b = KLM1023;
        for byte in &mut a[7..] {
            *byte = 0x00;
        }
        for byte in &mut b[7..] {
            *byte = 0xff;
        }
        assert_eq!(
            modes_checksum(&a, MessageBits::Short),
            modes_checksum(&b, MessageBits::Short)
        );
    }

    #[test]
    fn short_checksum_of_df11_all_call_is_the_interrogator_code() {
        // A DF11 reply with the address in bytes 1..4 and parity equal to the
        // CRC of the first four bytes has syndrome 0 (IID 0).
        let mut msg = [0_u8; 14];
        msg[..4].copy_from_slice(&[0x5d, 0x48, 0x40, 0xd6]);
        let crc = modes_checksum(&msg, MessageBits::Short);
        msg[4] = u8::try_from((crc >> 16) & 0xff).unwrap();
        msg[5] = u8::try_from((crc >> 8) & 0xff).unwrap();
        msg[6] = u8::try_from(crc & 0xff).unwrap();
        assert_eq!(modes_checksum(&msg, MessageBits::Short), 0);
    }

    #[test]
    fn single_bit_syndromes_match_checksum_of_one_hot_messages() {
        let syndromes = single_bit_syndromes();
        for (bit, &syndrome) in syndromes.iter().enumerate() {
            let mut msg = [0_u8; 14];
            msg[bit / 8] = 0x80 >> (bit % 8);
            assert_eq!(
                modes_checksum(&msg, MessageBits::Long),
                syndrome,
                "bit {bit}"
            );
        }
        // The last 24 bits are the parity field itself.
        assert_eq!(syndromes[111], 1);
        assert_eq!(syndromes[88], 0x0080_0000);
    }
}
