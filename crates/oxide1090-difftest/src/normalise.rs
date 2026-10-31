// Copyright (C) 2026 Fred Clausen
// SPDX-License-Identifier: GPL-3.0-or-later

//! A hook for later tasks to strip a known, acceptable source of
//! difference (a timestamp, a PID, ...) out of a [`Capture`] before
//! [`compare`] runs. No implementations exist yet: this task only
//! establishes the shape so later differential tests can add one without
//! changing [`compare`] itself.

use crate::capture::Capture;
use crate::compare::{Comparison, compare};

/// Mutates a [`Capture`] in place to remove one known, acceptable source
/// of difference before [`compare_with`] compares it against another.
///
/// Implementations are added by later tasks as specific normalisations
/// become necessary -- for example, stripping a `readsb` run's PID or
/// wall-clock timestamp out of its output before a byte-exact comparison
/// that should otherwise be exact.
pub trait Normalise {
    /// Applies this normalisation to `capture`, in place.
    fn normalise(&self, capture: &mut Capture);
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
    use super::{Normalise, compare_with};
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
