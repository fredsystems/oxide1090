// Copyright (C) 2026 Fred Clausen
// SPDX-License-Identifier: GPL-3.0-or-later

//! What to run and how: arguments, optional stdin, a timeout, the
//! `argv[0]` and environment the child sees, and the working directory a
//! differential test observes afterward.

use std::env;
use std::ffi::OsString;
use std::path::PathBuf;
use std::time::Duration;

/// How long [`Invocation::new`] lets a child run before it is killed.
const DEFAULT_TIMEOUT: Duration = Duration::from_secs(10);

/// The environment a child process is started with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Environment {
    /// The child inherits this process's environment unchanged.
    Inherit,
    /// The child's environment is cleared, then only these `(name, value)`
    /// pairs are set.
    Exact(Vec<(OsString, OsString)>),
}

impl Environment {
    /// An environment that does not vary with the machine or the caller:
    /// `LC_ALL=C`, `TZ=UTC`, and `PATH` copied from this process (omitted
    /// when this process has no `PATH`). Every other variable is dropped.
    #[must_use]
    pub fn deterministic() -> Self {
        Self::deterministic_with_path(env::var_os("PATH"))
    }

    /// [`Environment::deterministic`], with this process's `PATH` supplied
    /// by the caller.
    fn deterministic_with_path(path: Option<OsString>) -> Self {
        let mut pairs = vec![
            (OsString::from("LC_ALL"), OsString::from("C")),
            (OsString::from("TZ"), OsString::from("UTC")),
        ];
        if let Some(path) = path {
            pairs.push((OsString::from("PATH"), path));
        }
        Self::Exact(pairs)
    }
}

/// One child-process invocation for [`crate::run`] to capture.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Invocation {
    /// Arguments passed to the binary (`argv[1..]`; the binary path
    /// itself is `argv[0]` unless [`Invocation::argv0`] overrides it, and
    /// is supplied separately, to [`crate::run`]).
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
    /// The `argv[0]` the child is started with. `None` keeps the binary
    /// path, which is what the OS does by default.
    pub argv0: Option<OsString>,
    /// The environment the child is started with.
    pub env: Environment,
}

impl Invocation {
    /// An invocation of `args` in `workdir` with every other field at its
    /// default: no stdin, a 10 second timeout, `argv[0]` left as the binary
    /// path, and [`Environment::deterministic`].
    #[must_use]
    pub fn new(args: Vec<OsString>, workdir: PathBuf) -> Self {
        Self {
            args,
            stdin: None,
            timeout: DEFAULT_TIMEOUT,
            workdir,
            argv0: None,
            env: Environment::deterministic(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{DEFAULT_TIMEOUT, Environment, Invocation};
    use std::ffi::OsString;
    use std::path::PathBuf;
    use std::time::Duration;

    fn pair(name: &str, value: &str) -> (OsString, OsString) {
        (OsString::from(name), OsString::from(value))
    }

    #[test]
    fn deterministic_environment_carries_the_given_path() {
        assert_eq!(
            Environment::deterministic_with_path(Some(OsString::from("/a:/b"))),
            Environment::Exact(vec![
                pair("LC_ALL", "C"),
                pair("TZ", "UTC"),
                pair("PATH", "/a:/b"),
            ])
        );
    }

    #[test]
    fn deterministic_environment_omits_an_unset_path() {
        assert_eq!(
            Environment::deterministic_with_path(None),
            Environment::Exact(vec![pair("LC_ALL", "C"), pair("TZ", "UTC")])
        );
    }

    #[test]
    fn deterministic_uses_this_process_path() {
        let expected = Environment::deterministic_with_path(std::env::var_os("PATH"));
        assert_eq!(Environment::deterministic(), expected);
    }

    #[test]
    fn new_applies_the_documented_defaults() {
        let invocation = Invocation::new(vec![OsString::from("--help")], PathBuf::from("/work"));
        assert_eq!(invocation.args, vec![OsString::from("--help")]);
        assert_eq!(invocation.stdin, None);
        assert_eq!(invocation.timeout, Duration::from_secs(10));
        assert_eq!(invocation.timeout, DEFAULT_TIMEOUT);
        assert_eq!(invocation.workdir, PathBuf::from("/work"));
        assert_eq!(invocation.argv0, None);
        assert_eq!(invocation.env, Environment::deterministic());
    }
}
