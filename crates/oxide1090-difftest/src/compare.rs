// Copyright (C) 2026 Fred Clausen
// SPDX-License-Identifier: GPL-3.0-or-later

//! Byte-exact comparison of two [`Capture`]s.

use std::fmt;
use std::path::PathBuf;
use std::process::ExitStatus;

use crate::capture::{Capture, FileEntry};

/// How many bytes of context to show on each side of a mismatch.
const CONTEXT_WINDOW: usize = 16;

/// Compares two captures byte-exactly: exit status, stdout, stderr, and
/// every file found under each capture's `workdir`.
///
/// Every file present on only one side is reported. Among files present
/// on both sides, only the first (in path order) whose contents or
/// symlink target differ is reported -- once a differential test has one
/// concrete mismatch to investigate, enumerating every other differing
/// file adds noise rather than signal.
#[must_use]
pub fn compare(a: &Capture, b: &Capture) -> Comparison {
    let exit_status = (a.exit_status != b.exit_status).then_some((a.exit_status, b.exit_status));
    let stdout = first_byte_diff(&a.stdout, &b.stdout);
    let stderr = first_byte_diff(&a.stderr, &b.stderr);

    let files_only_in_a: Vec<PathBuf> = a
        .files
        .keys()
        .filter(|path| !b.files.contains_key(*path))
        .cloned()
        .collect();
    let files_only_in_b: Vec<PathBuf> = b
        .files
        .keys()
        .filter(|path| !a.files.contains_key(*path))
        .cloned()
        .collect();

    let first_file_diff = a.files.iter().find_map(|(path, entry_a)| {
        let entry_b = b.files.get(path)?;
        file_difference(entry_a, entry_b).map(|diff| (path.clone(), diff))
    });

    Comparison {
        exit_status,
        stdout,
        stderr,
        files_only_in_a,
        files_only_in_b,
        first_file_diff,
    }
}

/// Compares two byte slices, returning `None` when they are identical or
/// `Some` describing the first point at which they disagree.
fn first_byte_diff(a: &[u8], b: &[u8]) -> Option<ByteDiff> {
    let common_len = a.len().min(b.len());
    let offset = (0..common_len)
        .find(|&index| a.get(index) != b.get(index))
        .unwrap_or(common_len);
    if offset == a.len() && offset == b.len() {
        return None;
    }
    Some(ByteDiff {
        offset,
        len_a: a.len(),
        len_b: b.len(),
        context_a: context_window(a, offset),
        context_b: context_window(b, offset),
    })
}

/// Up to [`CONTEXT_WINDOW`] bytes before `offset` and at/after it, from
/// `bytes`. `offset` is always within `0..=bytes.len()` for every caller
/// in this module, so the computed range is always in bounds.
fn context_window(bytes: &[u8], offset: usize) -> Vec<u8> {
    let start = offset.saturating_sub(CONTEXT_WINDOW);
    let end = offset.saturating_add(CONTEXT_WINDOW).min(bytes.len());
    bytes.get(start..end).map_or_else(Vec::new, <[u8]>::to_vec)
}

/// Compares two same-path [`FileEntry`] values.
fn file_difference(a: &FileEntry, b: &FileEntry) -> Option<FileDifference> {
    match (a, b) {
        (FileEntry::Regular(bytes_a), FileEntry::Regular(bytes_b)) => {
            first_byte_diff(bytes_a, bytes_b).map(FileDifference::Content)
        }
        (FileEntry::Symlink(target_a), FileEntry::Symlink(target_b)) => (target_a != target_b)
            .then(|| FileDifference::SymlinkTarget {
                target_a: target_a.clone(),
                target_b: target_b.clone(),
            }),
        (FileEntry::Regular(_), FileEntry::Symlink(_))
        | (FileEntry::Symlink(_), FileEntry::Regular(_)) => Some(FileDifference::KindMismatch),
    }
}

/// Where two byte streams first disagree.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ByteDiff {
    /// The first byte offset at which the two streams disagree, or, when
    /// one stream is a prefix of the other, that shorter length.
    pub offset: usize,
    /// The first stream's total length.
    pub len_a: usize,
    /// The second stream's total length.
    pub len_b: usize,
    /// Up to [`CONTEXT_WINDOW`] bytes before `offset` and at/after it,
    /// from the first stream.
    pub context_a: Vec<u8>,
    /// The same window, from the second stream.
    pub context_b: Vec<u8>,
}

impl fmt::Display for ByteDiff {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(
            f,
            "differs at byte offset {} (lengths: {} vs {})",
            self.offset, self.len_a, self.len_b
        )?;
        writeln!(f, "  a: {}", hex_dump(&self.context_a))?;
        write!(f, "  b: {}", hex_dump(&self.context_b))
    }
}

/// Renders `bytes` as lowercase, space-separated hex pairs.
fn hex_dump(bytes: &[u8]) -> String {
    bytes
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect::<Vec<_>>()
        .join(" ")
}

/// How two same-path file entries differ.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FileDifference {
    /// Both sides are regular files whose contents first disagree as
    /// described.
    Content(ByteDiff),
    /// Both sides are symlinks, but to different targets.
    SymlinkTarget {
        /// The first side's target.
        target_a: PathBuf,
        /// The second side's target.
        target_b: PathBuf,
    },
    /// One side is a regular file and the other is a symlink.
    KindMismatch,
}

impl fmt::Display for FileDifference {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Content(diff) => write!(f, "{diff}"),
            Self::SymlinkTarget { target_a, target_b } => write!(
                f,
                "symlink target differs: {} vs {}",
                target_a.display(),
                target_b.display()
            ),
            Self::KindMismatch => write!(f, "one side is a regular file, the other a symlink"),
        }
    }
}

/// The result of [`compare`]: a value type describing every observed
/// difference between two [`Capture`]s, if any.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Comparison {
    exit_status: Option<(ExitStatus, ExitStatus)>,
    stdout: Option<ByteDiff>,
    stderr: Option<ByteDiff>,
    files_only_in_a: Vec<PathBuf>,
    files_only_in_b: Vec<PathBuf>,
    first_file_diff: Option<(PathBuf, FileDifference)>,
}

impl Comparison {
    /// Whether every observed field of the two captures was identical.
    #[must_use]
    pub const fn is_identical(&self) -> bool {
        self.exit_status.is_none()
            && self.stdout.is_none()
            && self.stderr.is_none()
            && self.files_only_in_a.is_empty()
            && self.files_only_in_b.is_empty()
            && self.first_file_diff.is_none()
    }
}

impl fmt::Display for Comparison {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.is_identical() {
            return f.write_str("identical");
        }
        if let Some((status_a, status_b)) = self.exit_status {
            writeln!(f, "exit status differs: {status_a} vs {status_b}")?;
        }
        if let Some(diff) = &self.stdout {
            writeln!(f, "stdout {diff}")?;
        }
        if let Some(diff) = &self.stderr {
            writeln!(f, "stderr {diff}")?;
        }
        for path in &self.files_only_in_a {
            writeln!(f, "only in a: {}", path.display())?;
        }
        for path in &self.files_only_in_b {
            writeln!(f, "only in b: {}", path.display())?;
        }
        if let Some((path, diff)) = &self.first_file_diff {
            write!(f, "{}: {diff}", path.display())?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::{FileDifference, compare};
    use crate::{Capture, FileEntry};
    use std::collections::BTreeMap;
    use std::os::unix::process::ExitStatusExt as _;
    use std::path::PathBuf;
    use std::process::ExitStatus;

    fn capture(exit_code: i32, stdout: &[u8], stderr: &[u8]) -> Capture {
        Capture {
            exit_status: ExitStatus::from_raw(exit_code),
            stdout: stdout.to_vec(),
            stderr: stderr.to_vec(),
            files: BTreeMap::new(),
        }
    }

    #[test]
    fn identical_captures_compare_as_identical() {
        let a = capture(0, b"out", b"err");
        let b = capture(0, b"out", b"err");
        let comparison = compare(&a, &b);
        assert!(comparison.is_identical());
        assert_eq!(comparison.to_string(), "identical");
    }

    #[test]
    fn differing_stdout_byte_is_reported_with_its_offset() {
        let a = capture(0, b"hello world", b"");
        let b = capture(0, b"hello earth", b"");
        let comparison = compare(&a, &b);
        assert!(!comparison.is_identical());
        let diff = comparison.stdout.as_ref().expect("stdout differs");
        assert_eq!(diff.offset, 6);
        assert_eq!(diff.len_a, 11);
        assert_eq!(diff.len_b, 11);
        assert!(comparison.to_string().contains("stdout differs"));
    }

    #[test]
    fn exit_status_mismatch_is_reported() {
        let a = capture(0, b"", b"");
        let b = capture(1, b"", b"");
        let comparison = compare(&a, &b);
        assert!(!comparison.is_identical());
        assert!(comparison.to_string().contains("exit status differs"));
    }

    #[test]
    fn a_file_present_on_only_one_side_is_reported() {
        let mut a = capture(0, b"", b"");
        a.files.insert(
            PathBuf::from("only-in-a.txt"),
            FileEntry::Regular(b"content".to_vec()),
        );
        let b = capture(0, b"", b"");
        let comparison = compare(&a, &b);
        assert!(!comparison.is_identical());
        assert_eq!(
            comparison.files_only_in_a,
            vec![PathBuf::from("only-in-a.txt")]
        );
        assert_eq!(comparison.files_only_in_b, Vec::<PathBuf>::new());
        assert!(comparison.to_string().contains("only in a: only-in-a.txt"));
    }

    #[test]
    fn a_file_present_on_only_the_other_side_is_reported() {
        let a = capture(0, b"", b"");
        let mut b = capture(0, b"", b"");
        b.files.insert(
            PathBuf::from("only-in-b.txt"),
            FileEntry::Regular(b"content".to_vec()),
        );
        let comparison = compare(&a, &b);
        assert_eq!(
            comparison.files_only_in_b,
            vec![PathBuf::from("only-in-b.txt")]
        );
    }

    #[test]
    fn differing_file_contents_report_the_first_differing_path() {
        let mut a = capture(0, b"", b"");
        a.files
            .insert(PathBuf::from("a.txt"), FileEntry::Regular(b"same".to_vec()));
        a.files
            .insert(PathBuf::from("b.txt"), FileEntry::Regular(b"left".to_vec()));
        let mut b = capture(0, b"", b"");
        b.files
            .insert(PathBuf::from("a.txt"), FileEntry::Regular(b"same".to_vec()));
        b.files.insert(
            PathBuf::from("b.txt"),
            FileEntry::Regular(b"right".to_vec()),
        );
        let comparison = compare(&a, &b);
        let (path, diff) = comparison.first_file_diff.expect("b.txt differs");
        assert_eq!(path, PathBuf::from("b.txt"));
        assert!(matches!(diff, FileDifference::Content(_)));
    }

    #[test]
    fn symlinks_to_different_targets_are_reported() {
        let mut a = capture(0, b"", b"");
        a.files.insert(
            PathBuf::from("link"),
            FileEntry::Symlink(PathBuf::from("target-a")),
        );
        let mut b = capture(0, b"", b"");
        b.files.insert(
            PathBuf::from("link"),
            FileEntry::Symlink(PathBuf::from("target-b")),
        );
        let comparison = compare(&a, &b);
        let (_, diff) = comparison.first_file_diff.expect("targets differ");
        assert!(matches!(diff, FileDifference::SymlinkTarget { .. }));
    }

    #[test]
    fn a_symlink_and_a_regular_file_at_the_same_path_is_a_kind_mismatch() {
        let mut a = capture(0, b"", b"");
        a.files.insert(
            PathBuf::from("thing"),
            FileEntry::Regular(b"content".to_vec()),
        );
        let mut b = capture(0, b"", b"");
        b.files.insert(
            PathBuf::from("thing"),
            FileEntry::Symlink(PathBuf::from("elsewhere")),
        );
        let comparison = compare(&a, &b);
        let (_, diff) = comparison.first_file_diff.expect("kinds differ");
        assert_eq!(diff, FileDifference::KindMismatch);
    }

    #[test]
    fn one_stream_being_a_prefix_of_the_other_is_still_a_difference() {
        let a = capture(0, b"hello", b"");
        let b = capture(0, b"hello world", b"");
        let comparison = compare(&a, &b);
        let diff = comparison.stdout.expect("prefix is still a difference");
        assert_eq!(diff.offset, 5);
    }
}
