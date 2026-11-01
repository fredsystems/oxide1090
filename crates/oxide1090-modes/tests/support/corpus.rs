// Copyright (C) 2026 Fred Clausen
// SPDX-License-Identifier: GPL-3.0-or-later

//! Sequences built from recorded inputs: the `sdre-rust-adsb-parser` raw
//! frames and Beast streams, and the maintainer's Beast capture when one is
//! supplied (`tests/fixtures/capture.beast`, at most 600 KB).

use std::fmt::Write as _;
use std::path::PathBuf;

use super::beast::{self, BeastFrame};
use super::interp::parse_hex;
use super::runner::{Sequence, Spec};
use super::sdre::{BEAST_STREAMS, RAW_FRAMES};

fn hex(bytes: &[u8]) -> String {
    let mut text = String::new();
    for byte in bytes {
        write!(text, "{byte:02x}").expect("writing to a String");
    }
    text
}

fn raw_frames() -> Vec<Vec<u8>> {
    RAW_FRAMES
        .iter()
        .map(|(_, _, text)| parse_hex(text).expect("the literals are hex"))
        .collect()
}

fn header_lines(header: &[&str]) -> String {
    let mut input = String::new();
    for directive in header {
        input.push_str(directive);
        input.push('\n');
    }
    input
}

/// The raw frames in order, then again after `!expire`s (so every address
/// is learned a second time), under the settings in `header`.
fn raw_sequence(name: &str, header: &[&str]) -> Sequence {
    let mut input = header_lines(header);
    for _ in 0..2 {
        for frame in raw_frames() {
            input.push_str(&hex(&frame));
            input.push('\n');
        }
        input.push_str("!expire\n!expire\n");
    }
    for frame in raw_frames() {
        input.push_str(&hex(&frame));
        input.push('\n');
    }
    Sequence {
        name: name.to_owned(),
        input,
    }
}

/// Every one-bit error of every raw frame (the format bits, the address
/// bits, the payload, and the parity), each preceded by the clean frame
/// every 64 flips so the sender stays known; and the two-bit errors: all of
/// them under `nfix` 2, the pairs with `(i + j) % 7 == 0` otherwise.
fn flips_sequence(nfix: u32) -> Sequence {
    let mut input = header_lines(&[&format!("!nfix {nfix}")]);
    for clean in raw_frames() {
        let bits = clean.len() * 8;
        let mut emitted = 0_usize;
        let mut push = |input: &mut String, frame: &[u8]| {
            if emitted.is_multiple_of(64) {
                input.push_str(&hex(&clean));
                input.push('\n');
            }
            emitted += 1;
            input.push_str(&hex(frame));
            input.push('\n');
        };
        for i in 0..bits {
            let mut frame = clean.clone();
            frame[i / 8] ^= 0x80 >> (i % 8);
            push(&mut input, &frame);
        }
        for i in 0..bits {
            for j in i + 1..bits {
                if nfix == 2 || (i + j) % 7 == 0 {
                    let mut frame = clean.clone();
                    frame[i / 8] ^= 0x80 >> (i % 8);
                    frame[j / 8] ^= 0x80 >> (j % 8);
                    push(&mut input, &frame);
                }
            }
        }
    }
    Sequence {
        name: format!("sdre frames with every one- and two-bit error, nfix {nfix}"),
        input,
    }
}

/// A Beast stream's frames as a program: each frame's timestamp, then its
/// message. The signal byte has no `decode_dump` directive and is dropped.
fn beast_sequence(name: &str, header: &[&str], frames: &[BeastFrame]) -> Sequence {
    let mut input = header_lines(header);
    for frame in frames {
        writeln!(input, "!timestamp {}", frame.timestamp).expect("writing to a String");
        input.push_str(&frame.hex());
        input.push('\n');
    }
    Sequence {
        name: name.to_owned(),
        input,
    }
}

/// The settings every Beast stream is replayed under.
const BEAST_SETTINGS: [(&str, &[&str]); 6] = [
    ("nfix 1", &[]),
    (
        "nfix 0, decode_all, remote",
        &["!nfix 0", "!decode_all 1", "!remote 1"],
    ),
    ("nfix 2, fixdf off", &["!nfix 2", "!fixdf 0"]),
    ("nfix 2, decode_all", &["!nfix 2", "!decode_all 1"]),
    (
        "verbatim, ingest, garbage",
        &["!verbatim 1", "!ingest 1", "!garbage 1"],
    ),
    ("nfix 0", &["!nfix 0"]),
];

fn stream_bytes(text: &str) -> Vec<u8> {
    parse_hex(text).expect("the literals are hex")
}

/// Every input taken from `sdre-rust-adsb-parser`.
pub(crate) fn sdre_specs() -> Vec<Spec> {
    let mut specs: Vec<Spec> = Vec::new();
    for nfix in 0..3_u32 {
        for decode_all in 0..2_u32 {
            specs.push(Box::new(move || {
                raw_sequence(
                    &format!("sdre raw frames, nfix {nfix}, decode_all {decode_all}"),
                    &[
                        &format!("!nfix {nfix}"),
                        &format!("!decode_all {decode_all}"),
                    ],
                )
            }));
        }
        specs.push(Box::new(move || flips_sequence(nfix)));
    }
    for (test, text) in BEAST_STREAMS {
        for (settings, header) in BEAST_SETTINGS {
            specs.push(Box::new(move || {
                let frames = beast::frames(&stream_bytes(text));
                beast_sequence(&format!("sdre Beast {test}, {settings}"), header, &frames)
            }));
        }
    }
    specs
}

/// Where the maintainer's capture goes.
fn capture_path() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("capture.beast")
}

/// The sequences of the maintainer's capture, or none (with a note) when it
/// has not been supplied.
pub(crate) fn capture_specs() -> Vec<Spec> {
    let path = capture_path();
    let Ok(bytes) = std::fs::read(&path) else {
        eprintln!(
            "note: {} is not present; the capture sequences are skipped",
            path.display()
        );
        return Vec::new();
    };
    eprintln!("note: replaying {} ({} bytes)", path.display(), bytes.len());
    let mut specs: Vec<Spec> = Vec::new();
    for (settings, header) in BEAST_SETTINGS {
        let bytes = bytes.clone();
        specs.push(Box::new(move || {
            let frames = beast::frames(&bytes);
            beast_sequence(&format!("capture, {settings}"), header, &frames)
        }));
    }
    specs
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_sdre_streams_hold_frames_of_every_kind() {
        let mut kinds = [0_usize; 3];
        for (_, text) in BEAST_STREAMS {
            for frame in beast::frames(&stream_bytes(text)) {
                match frame.payload.len() {
                    2 => kinds[0] += 1,
                    7 => kinds[1] += 1,
                    14 => kinds[2] += 1,
                    other => panic!("a {other}-byte frame"),
                }
            }
        }
        assert!(kinds.iter().all(|&count| count > 10), "{kinds:?}");
    }

    #[test]
    fn the_double_escape_stream_extracts_every_frame_sdre_counts() {
        let (_, text) = BEAST_STREAMS[4];
        assert_eq!(beast::frames(&stream_bytes(text)).len(), 24);
    }

    #[test]
    fn raw_frames_are_all_short_or_long() {
        assert_eq!(RAW_FRAMES.len(), 17);
        for frame in raw_frames() {
            assert!(matches!(frame.len(), 7 | 14));
        }
    }

    #[test]
    fn beast_sequences_set_the_timestamp_before_each_frame() {
        let frames = vec![BeastFrame {
            timestamp: 42,
            signal: 1,
            payload: vec![0x12, 0x34],
        }];
        let sequence = beast_sequence("x", &["!nfix 0"], &frames);
        assert_eq!(sequence.input, "!nfix 0\n!timestamp 42\n1234\n");
    }
}
