// Copyright (C) 2026 Fred Clausen
// SPDX-License-Identifier: GPL-3.0-or-later

//! A hook to strip a known, acceptable source of difference (a
//! timestamp, a version string, ...) out of a [`Capture`] before
//! [`compare`] runs, without changing [`compare`] itself. [`LogTimestamps`]
//! and [`VersionLine`] are the implementations the command-line
//! differential tests use.

use crate::capture::Capture;
use crate::compare::{Comparison, compare};

/// Mutates a [`Capture`] in place to remove one known, acceptable source
/// of difference before [`compare_with`] compares it against another.
///
/// Implementations are added as specific normalisations become necessary
/// -- for example, stripping a `readsb` run's wall-clock log timestamp
/// out of its output before a byte-exact comparison that should otherwise
/// be exact.
pub trait Normalise {
    /// Applies this normalisation to `capture`, in place.
    fn normalise(&self, capture: &mut Capture);
}

/// The shape of a `readsb` `log_with_timestamp` prefix up to and
/// including the space after the milliseconds: `d` stands for one ASCII
/// digit, every other byte matches itself. A zone abbreviation, `]`, and
/// one more space follow.
const TIMESTAMP_TEMPLATE: &[u8] = b"[dddd-dd-dd dd:dd:dd.ddd ";

/// What [`LogTimestamps`] replaces a whole timestamp prefix with.
const TIMESTAMP_REPLACEMENT: &[u8] = b"[<timestamp>] ";

/// The start of the line [`VersionLine`] rewrites.
const VERSION_PREFIX: &[u8] = b"readsb version: ";

/// What [`VersionLine`] replaces the rest of a version line with.
const VERSION_REPLACEMENT: &[u8] = b"<version>";

/// Replaces every `readsb` log timestamp prefix in stderr,
/// `[YYYY-MM-DD HH:MM:SS.mmm ZONE] `, with `[<timestamp>] `.
///
/// The zone is one or more bytes that are neither `]` nor a newline. A
/// bracketed run that does not match that shape exactly is left alone.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct LogTimestamps;

impl Normalise for LogTimestamps {
    fn normalise(&self, capture: &mut Capture) {
        capture.stderr = replace_timestamps(&capture.stderr);
    }
}

/// Replaces the remainder of every line starting `readsb version: ` with
/// `<version>`, in both stdout and stderr. The C reference and oxide1090
/// have different version strings by design.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct VersionLine;

impl Normalise for VersionLine {
    fn normalise(&self, capture: &mut Capture) {
        capture.stdout = replace_version_lines(&capture.stdout);
        capture.stderr = replace_version_lines(&capture.stderr);
    }
}

/// The length of the timestamp prefix at the start of `bytes`, including
/// the `]` and the space after it, or `None` when `bytes` does not start
/// with one.
fn timestamp_prefix_len(bytes: &[u8]) -> Option<usize> {
    let template_len = TIMESTAMP_TEMPLATE.len();
    let head = bytes.get(..template_len)?;
    let shape_matches = head.iter().zip(TIMESTAMP_TEMPLATE).all(|(&byte, &want)| {
        if want == b'd' {
            byte.is_ascii_digit()
        } else {
            byte == want
        }
    });
    if !shape_matches {
        return None;
    }
    let after_time = bytes.get(template_len..)?;
    let zone_len = after_time
        .iter()
        .position(|&byte| byte == b']' || byte == b'\n')?;
    if zone_len == 0 || after_time.get(zone_len) != Some(&b']') {
        return None;
    }
    let after_bracket = zone_len.checked_add(1)?;
    if after_time.get(after_bracket) != Some(&b' ') {
        return None;
    }
    template_len
        .checked_add(after_bracket)
        .and_then(|len| len.checked_add(1))
}

/// `input` with every timestamp prefix replaced by
/// [`TIMESTAMP_REPLACEMENT`].
fn replace_timestamps(input: &[u8]) -> Vec<u8> {
    let mut output = Vec::with_capacity(input.len());
    let mut rest = input;
    while let Some(position) = rest.iter().position(|&byte| byte == b'[') {
        let (before, tail) = rest.split_at(position);
        output.extend_from_slice(before);
        if let Some(len) = timestamp_prefix_len(tail) {
            output.extend_from_slice(TIMESTAMP_REPLACEMENT);
            rest = tail.get(len..).unwrap_or_default();
        } else {
            output.push(b'[');
            rest = tail.get(1..).unwrap_or_default();
        }
    }
    output.extend_from_slice(rest);
    output
}

/// `input` with the remainder of every [`VERSION_PREFIX`] line replaced
/// by [`VERSION_REPLACEMENT`], keeping each line's own terminator.
fn replace_version_lines(input: &[u8]) -> Vec<u8> {
    let mut output = Vec::with_capacity(input.len());
    for line in input.split_inclusive(|&byte| byte == b'\n') {
        if line.starts_with(VERSION_PREFIX) {
            output.extend_from_slice(VERSION_PREFIX);
            output.extend_from_slice(VERSION_REPLACEMENT);
            if line.ends_with(b"\n") {
                output.push(b'\n');
            }
        } else {
            output.extend_from_slice(line);
        }
    }
    output
}

/// Applies every hook in `normalisers`, in order, to a clone of each
/// capture, then [`compare`]s the results.
///
/// `a` and `b` are never mutated: [`Normalise::normalise`] only ever sees
/// clones.
#[must_use]
pub fn compare_with(a: &Capture, b: &Capture, normalisers: &[&dyn Normalise]) -> Comparison {
    let mut a = a.clone();
    let mut b = b.clone();
    for normaliser in normalisers {
        normaliser.normalise(&mut a);
        normaliser.normalise(&mut b);
    }
    compare(&a, &b)
}

#[cfg(test)]
mod tests {
    use super::{LogTimestamps, Normalise, VersionLine, compare_with};
    use crate::Capture;
    use std::collections::BTreeMap;
    use std::os::unix::process::ExitStatusExt as _;
    use std::process::ExitStatus;

    /// A normaliser that clears stdout, standing in for a later task's
    /// "strip the timestamp" / "strip the PID" normalisation.
    struct ClearStdout;

    impl Normalise for ClearStdout {
        fn normalise(&self, capture: &mut Capture) {
            capture.stdout.clear();
        }
    }

    fn capture(stdout: &[u8]) -> Capture {
        Capture {
            exit_status: ExitStatus::from_raw(0),
            stdout: stdout.to_vec(),
            stderr: Vec::new(),
            files: BTreeMap::new(),
        }
    }

    #[test]
    fn without_a_normaliser_differing_stdout_is_reported() {
        let a = capture(b"run one, pid 123");
        let b = capture(b"run two, pid 456");
        let comparison = compare_with(&a, &b, &[]);
        assert!(!comparison.is_identical());
    }

    #[test]
    fn a_normaliser_can_make_an_otherwise_differing_capture_compare_identical() {
        let a = capture(b"run one, pid 123");
        let b = capture(b"run two, pid 456");
        let hooks: &[&dyn Normalise] = &[&ClearStdout];
        let comparison = compare_with(&a, &b, hooks);
        assert!(comparison.is_identical());
    }

    fn capture_with(stdout: &[u8], stderr: &[u8]) -> Capture {
        Capture {
            stderr: stderr.to_vec(),
            ..capture(stdout)
        }
    }

    fn normalised_stderr(normaliser: &dyn Normalise, stderr: &[u8]) -> Vec<u8> {
        let mut capture = capture_with(b"", stderr);
        normaliser.normalise(&mut capture);
        capture.stderr
    }

    #[test]
    fn log_timestamps_replaces_the_prefix_and_leaves_other_lines() {
        let stderr = b"invoked by: x\n[2026-10-31 17:47:31.205 MDT] readsb starting up.\n\
readsb version: 3.16.20 wiedehopf git: 6a8287d\n";
        assert_eq!(
            normalised_stderr(&LogTimestamps, stderr),
            b"invoked by: x\n[<timestamp>] readsb starting up.\n\
readsb version: 3.16.20 wiedehopf git: 6a8287d\n"
                .to_vec()
        );
    }

    #[test]
    fn log_timestamps_replaces_every_occurrence_with_any_zone() {
        let stderr = b"[2026-10-31 17:47:31.205 MDT] one\n[2026-01-02 03:04:05.006 +0530] two [2026-01-02 03:04:05.006 UTC] three";
        assert_eq!(
            normalised_stderr(&LogTimestamps, stderr),
            b"[<timestamp>] one\n[<timestamp>] two [<timestamp>] three".to_vec()
        );
    }

    #[test]
    fn log_timestamps_leaves_stdout_alone() {
        let mut capture = capture_with(b"[2026-10-31 17:47:31.205 MDT] out\n", b"");
        LogTimestamps.normalise(&mut capture);
        assert_eq!(capture.stdout, b"[2026-10-31 17:47:31.205 MDT] out\n");
    }

    #[test]
    fn log_timestamps_ignores_malformed_prefixes() {
        let samples: &[&[u8]] = &[
            b"",
            b"[",
            b"[]",
            b"[2026-10-31 17:47:31.205 MDT]no trailing space\n",
            b"[2026-10-31 17:47:31.205 MDT",
            b"[2026-10-31 17:47:31.205 ] empty zone\n",
            b"[2026-10-31 17:47:31.205 MDT\n] zone spans a newline\n",
            b"[2026-10-31 17:47:31 MDT] no milliseconds\n",
            b"[2026-10-31 17:47:31.20 MDT] short milliseconds\n",
            b"[26-10-31 17:47:31.205 MDT] short year\n",
            b"[2026-10-31T17:47:31.205 MDT] wrong separator\n",
            b"[2026-1x-31 17:47:31.205 MDT] not a digit\n",
            b" [2026-10-31 17:47:31.205MDT] no space before zone\n",
            b"[not a timestamp] text\n",
        ];
        for sample in samples {
            assert_eq!(
                normalised_stderr(&LogTimestamps, sample),
                sample.to_vec(),
                "{:?}",
                String::from_utf8_lossy(sample)
            );
        }
    }

    #[test]
    fn log_timestamps_recovers_after_a_failed_match() {
        let stderr = b"[[2026-10-31 17:47:31.205 MDT] nested\n";
        assert_eq!(
            normalised_stderr(&LogTimestamps, stderr),
            b"[[<timestamp>] nested\n".to_vec()
        );
    }

    #[test]
    fn version_line_replaces_the_remainder_in_stdout_and_stderr() {
        let mut capture = capture_with(
            b"readsb version: 3.16.20 wiedehopf git: 6a8287d\nother\n",
            b"hello\nreadsb version: oxide1090 0.1.0\n",
        );
        VersionLine.normalise(&mut capture);
        assert_eq!(capture.stdout, b"readsb version: <version>\nother\n");
        assert_eq!(capture.stderr, b"hello\nreadsb version: <version>\n");
    }

    #[test]
    fn version_line_handles_a_final_line_without_a_newline() {
        let mut capture = capture_with(b"readsb version: 3.16.20", b"");
        VersionLine.normalise(&mut capture);
        assert_eq!(capture.stdout, b"readsb version: <version>");
    }

    #[test]
    fn version_line_only_matches_at_the_start_of_a_line() {
        let samples: &[&[u8]] = &[
            b"",
            b"  readsb version: 3.16.20\n",
            b"the readsb version: 3.16.20\n",
            b"readsb version:3.16.20\n",
            b"readsb version:\n",
            b"Readsb version: 3.16.20\n",
        ];
        for sample in samples {
            let mut capture = capture_with(sample, sample);
            VersionLine.normalise(&mut capture);
            assert_eq!(capture.stdout, sample.to_vec());
            assert_eq!(capture.stderr, sample.to_vec());
        }
    }

    #[test]
    fn both_normalisers_make_two_differing_runs_compare_identical() {
        let a = capture_with(
            b"readsb version: 3.16.20 wiedehopf git: 6a8287d\n",
            b"[2026-10-31 17:47:31.205 MDT] readsb starting up.\n",
        );
        let b = capture_with(
            b"readsb version: oxide1090 0.1.0\n",
            b"[2026-11-01 01:02:03.999 UTC] readsb starting up.\n",
        );
        assert!(!compare_with(&a, &b, &[]).is_identical());
        let hooks: &[&dyn Normalise] = &[&LogTimestamps, &VersionLine];
        assert!(compare_with(&a, &b, hooks).is_identical());
    }

    #[test]
    fn compare_with_does_not_mutate_its_inputs() {
        let a = capture(b"original");
        let b = capture(b"original");
        let hooks: &[&dyn Normalise] = &[&ClearStdout];
        let _ = compare_with(&a, &b, hooks);
        assert_eq!(a.stdout, b"original");
        assert_eq!(b.stdout, b"original");
    }
}
