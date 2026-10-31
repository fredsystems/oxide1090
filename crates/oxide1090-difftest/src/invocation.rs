// Copyright (C) 2026 Fred Clausen
// SPDX-License-Identifier: GPL-3.0-or-later

//! What to run and how: arguments, optional stdin, a timeout, and the
//! working directory a differential test observes afterward.

use std::ffi::OsString;
use std::path::PathBuf;
use std::time::Duration;

/// One child-process invocation for [`crate::run`] to capture.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Invocation {
    /// Arguments passed to the binary (`argv[1..]`; the binary path
    /// itself is `argv[0]` and is supplied separately, to [`crate::run`]).
    pub args: Vec<OsString>,
    /// Bytes written to the child's stdin, then the pipe is closed. `None`
    /// runs the child with its stdin already closed (`/dev/null`), rather
    /// than inherited from this process.
    pub stdin: Option<Vec<u8>>,
    /// How long to wait for the child to exit on its own before it is
    /// killed and [`crate::RunError::TimedOut`] is returned.
    pub timeout: Duration,
    /// The child's working directory, and the directory [`crate::run`]
    /// walks afterward to populate [`crate::Capture::files`]. Must exist
    /// before [`crate::run`] is called; `run` does not create it.
    pub workdir: PathBuf,
}
