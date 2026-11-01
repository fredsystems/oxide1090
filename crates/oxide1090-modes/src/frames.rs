// Copyright (C) 2026 Fred Clausen
// SPDX-License-Identifier: GPL-3.0-or-later

//! Frame construction for the unit tests: frames with a chosen CRC syndrome,
//! and single-bit corruption.

use oxide1090_crc::{MessageBits, modes_checksum};
use oxide1090_modes_message::ModesMessage;

/// A frame from `bytes`, zero-padded to 14 bytes.
pub(crate) fn pad(bytes: &[u8]) -> [u8; 14] {
    let mut frame = [0_u8; 14];
    frame[..bytes.len()].copy_from_slice(bytes);
    frame
}

/// A frame from a hex string of 7 or 14 bytes, zero-padded.
pub(crate) fn hex(text: &str) -> [u8; 14] {
    let bytes: Vec<u8> = text
        .as_bytes()
        .chunks(2)
        .map(|pair| u8::from_str_radix(std::str::from_utf8(pair).unwrap(), 16).unwrap())
        .collect();
    pad(&bytes)
}

/// A frame whose leading bytes are `body` and whose last three bytes are set
/// so that the CRC syndrome is exactly `syndrome`.
///
/// `body` is the frame without its three parity bytes: 4 bytes for a short
/// frame, 11 for a long one. For DF17/18 the syndrome is 0 (a good CRC); for
/// the address/parity formats it is the sender's address.
pub(crate) fn with_syndrome(body: &[u8], bits: MessageBits, syndrome: u32) -> [u8; 14] {
    assert_eq!(body.len() + 3, bits.bytes());
    let mut frame = pad(body);
    let parity = modes_checksum(&frame, bits) ^ syndrome;
    let n = bits.bytes();
    frame[n - 3..n].copy_from_slice(&parity.to_be_bytes()[1..]);
    assert_eq!(modes_checksum(&frame, bits), syndrome);
    frame
}

/// Flips bit `bit` (0-based, from the most significant bit of byte 0).
pub(crate) fn flip(frame: &mut [u8; 14], bit: usize) {
    frame[bit / 8] ^= 0x80 >> (bit % 8);
}

/// The message the input path hands to decode: zeroed, with the frame and its
/// length in bits set.
pub(crate) fn message(frame: [u8; 14], msgbits: i32) -> ModesMessage {
    ModesMessage {
        msg: frame,
        msgbits,
        ..ModesMessage::default()
    }
}
