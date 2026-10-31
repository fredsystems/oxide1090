// Copyright (C) 2026 Fred Clausen
// SPDX-License-Identifier: GPL-3.0-or-later

//! Everything a differential test can observe about one [`crate::run`]:
//! exit status, stdout, stderr, and a snapshot of every file left behind
//! in the invocation's working directory.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::process::ExitStatus;

/// One file (or symlink) found under an [`crate::Invocation`]'s
/// `workdir` after the child exited.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FileEntry {
    /// A regular file's full contents.
    Regular(Vec<u8>),
    /// A symlink's target path, recorded as-is. Symlinks are never
    /// followed while snapshotting a workdir: following one could escape
    /// `workdir` entirely, or loop forever on a cycle the process under
    /// test created, neither of which is a property of the invocation a
    /// differential test is asking about. Two captures are considered to
    /// agree on a symlink when both sides point at the same target path,
    /// not when the targets' contents happen to match.
    Symlink(PathBuf),
}

/// Everything a differential test can observe about one [`crate::run`]
/// of a binary.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Capture {
    /// The child's exit status.
    pub exit_status: ExitStatus,
    /// Every byte the child wrote to stdout.
    pub stdout: Vec<u8>,
    /// Every byte the child wrote to stderr.
    pub stderr: Vec<u8>,
    /// Every file (or symlink) found under the invocation's `workdir`
    /// once the child exited, keyed by its path relative to `workdir`. A
    /// `BTreeMap` so iteration order is deterministic regardless of the
    /// directory walk's order.
    pub files: BTreeMap<PathBuf, FileEntry>,
}
