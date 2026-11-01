// Copyright (C) 2026 Fred Clausen
// SPDX-License-Identifier: GPL-3.0-or-later

//! A test-only Beast frame extractor.
//!
//! A Beast frame is `0x1a`, a type byte, a 6-byte timestamp, a signal byte,
//! and the message; type `'1'` carries 2 bytes (Mode A/C), `'2'` 7 bytes (Mode
//! S short), `'3'` 14 bytes (Mode S long). Within the timestamp, signal, and
//! message a literal `0x1a` is sent doubled. Bytes outside a recognised frame
//! are skipped, which also drops the readsb extension frames this suite does
//! not feed to `decode_dump`. A frame cut off by the end of the input is
//! dropped.
//!
//! This is not the network reader (Task 05); it only turns a recorded stream
//! into frames for the differential test.

use std::fmt::Write as _;

const ESCAPE: u8 = 0x1a;

/// One extracted frame.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct BeastFrame {
    /// The 48-bit timestamp, big-endian.
    pub(crate) timestamp: u64,
    /// The signal level byte.
    pub(crate) signal: u8,
    /// The message bytes: 2, 7, or 14.
    pub(crate) payload: Vec<u8>,
}

impl BeastFrame {
    /// The frame as a `decode_dump` input line: lower-case hex of the
    /// message.
    pub(crate) fn hex(&self) -> String {
        let mut text = String::new();
        for byte in &self.payload {
            write!(text, "{byte:02x}").expect("writing to a String");
        }
        text
    }
}

/// The message length of a frame type byte.
const fn payload_len(kind: u8) -> Option<usize> {
    match kind {
        b'1' => Some(2),
        b'2' => Some(7),
        b'3' => Some(14),
        _ => None,
    }
}

/// Reads `count` unescaped bytes starting at `at`; returns them and the
/// index after them, or the index to resume scanning from when the input
/// ends or an undoubled escape starts a new frame.
fn read_escaped(stream: &[u8], mut at: usize, count: usize) -> Result<(Vec<u8>, usize), usize> {
    let mut bytes = Vec::with_capacity(count);
    while bytes.len() < count {
        match stream.get(at) {
            None => return Err(stream.len()),
            Some(&ESCAPE) => {
                if stream.get(at + 1) == Some(&ESCAPE) {
                    bytes.push(ESCAPE);
                    at += 2;
                } else {
                    return Err(at);
                }
            }
            Some(&byte) => {
                bytes.push(byte);
                at += 1;
            }
        }
    }
    Ok((bytes, at))
}

/// Every complete Mode A/C, short, and long frame of `stream`, in order.
pub(crate) fn frames(stream: &[u8]) -> Vec<BeastFrame> {
    let mut frames = Vec::new();
    let mut at = 0;
    while at < stream.len() {
        if stream.get(at) != Some(&ESCAPE) {
            at += 1;
            continue;
        }
        let Some(len) = stream.get(at + 1).copied().and_then(payload_len) else {
            at += 1;
            continue;
        };
        match read_escaped(stream, at + 2, 7 + len) {
            Ok((bytes, next)) => {
                let (head, payload) = bytes.split_at(7);
                let timestamp = head[..6]
                    .iter()
                    .fold(0_u64, |acc, &byte| acc << 8 | u64::from(byte));
                frames.push(BeastFrame {
                    timestamp,
                    signal: head[6],
                    payload: payload.to_vec(),
                });
                at = next;
            }
            Err(resume) => at = resume.max(at + 1),
        }
    }
    frames
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_each_frame_type() {
        let mut stream = vec![0x1a, b'1', 0, 0, 0, 0, 0, 1, 0x20, 0x12, 0x34];
        stream.extend([0x1a, b'2', 0, 0, 0, 0, 0, 2, 0x30, 1, 2, 3, 4, 5, 6, 7]);
        stream.extend([0x1a, b'3', 0, 0, 0, 0, 0, 3, 0x40]);
        stream.extend(1..=14);
        let got = frames(&stream);
        assert_eq!(got.len(), 3);
        assert_eq!(got[0].payload, [0x12, 0x34]);
        assert_eq!(got[0].timestamp, 1);
        assert_eq!(got[0].signal, 0x20);
        assert_eq!(got[1].payload, [1, 2, 3, 4, 5, 6, 7]);
        assert_eq!(got[2].payload.len(), 14);
        assert_eq!(got[2].hex(), "0102030405060708090a0b0c0d0e");
    }

    #[test]
    fn doubled_escapes_are_one_byte_in_every_field() {
        let stream = [
            0x1a, b'1', 0, 0, 0, 0, 0, 0x1a, 0x1a, 0x1a, 0x1a, 0x1a, 0x1a, 0x1a, 0x1a,
        ];
        let got = frames(&stream);
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].timestamp, 0x1a);
        assert_eq!(got[0].signal, 0x1a);
        assert_eq!(got[0].payload, [0x1a, 0x1a]);
    }

    #[test]
    fn a_truncated_trailing_frame_is_dropped() {
        let mut stream = vec![0x1a, b'2', 0, 0, 0, 0, 0, 2, 0x30, 1, 2, 3, 4, 5, 6, 7];
        stream.extend([0x1a, b'3', 0, 0, 0, 0, 0, 3, 0x40, 1, 2]);
        assert_eq!(frames(&stream).len(), 1);
    }

    #[test]
    fn unknown_types_and_stray_bytes_are_skipped() {
        let mut stream = vec![0x00, 0x1a, 0xe3, 1, 2, 3];
        stream.extend([0x1a, b'1', 0, 0, 0, 0, 0, 1, 0x20, 0xab, 0xcd]);
        let got = frames(&stream);
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].payload, [0xab, 0xcd]);
    }

    #[test]
    fn an_undoubled_escape_inside_a_frame_starts_the_next_frame() {
        let mut stream = vec![0x1a, b'2', 0, 0, 0, 0, 0, 2];
        stream.extend([0x1a, b'1', 0, 0, 0, 0, 0, 1, 0x20, 0x01, 0x02]);
        let got = frames(&stream);
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].payload, [0x01, 0x02]);
    }
}
