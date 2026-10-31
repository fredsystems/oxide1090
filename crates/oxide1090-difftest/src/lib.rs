// Copyright (C) 2026 Fred Clausen
// SPDX-License-Identifier: GPL-3.0-or-later

//! C-versus-Rust differential test harness skeleton (`Documents/
//! MASTER_PLAN.md`: "byte-exact compatibility with the C reference is
//! correctness").
//!
//! This task (01.13) only establishes the shape every later differential
//! test builds on; no readsb behaviour is ported here.
//!
//! - [`Reference::from_env`] resolves the C readsb reference binary from
//!   `OXIDE1090_READSB_REFERENCE`, the environment variable the Nix dev
//!   shell exports for the `readsb-reference` flake package (Task 01.12).
//! - [`Invocation`] describes one child-process run: arguments, optional
//!   stdin, a timeout, and a working directory.
//! - [`run`] runs an [`Invocation`] against a binary and returns a
//!   [`Capture`]: exit status, stdout, stderr, and a snapshot of every
//!   file left behind in the working directory.
//! - [`compare`] compares two [`Capture`]s byte-exactly and returns a
//!   [`Comparison`]; [`Normalise`] and [`compare_with`] are the hook later
//!   tasks use to strip out an expected, benign difference (a timestamp,
//!   a PID) before comparing.
//!
//! # Examples
//!
//! ```no_run
//! use std::time::Duration;
//! use oxide1090_difftest::{Invocation, Reference, compare, run};
//!
//! let reference = Reference::from_env().expect("OXIDE1090_READSB_REFERENCE is set");
//! let invocation = Invocation {
//!     args: vec!["--help".into()],
//!     stdin: None,
//!     timeout: Duration::from_secs(5),
//!     workdir: std::env::temp_dir(),
//! };
//! let first = run(reference.path(), &invocation).expect("the reference runs");
//! let second = run(reference.path(), &invocation).expect("the reference runs again");
//! assert!(compare(&first, &second).is_identical());
//! ```

mod capture;
mod compare;
mod invocation;
mod normalise;
mod reference;
mod run;

pub use capture::{Capture, FileEntry};
pub use compare::{ByteDiff, Comparison, FileDifference, compare};
pub use invocation::Invocation;
pub use normalise::{Normalise, compare_with};
pub use reference::{Reference, ReferenceError};
pub use run::{PipeKind, RunError, run};
