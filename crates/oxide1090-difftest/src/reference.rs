// Copyright (C) 2026 Fred Clausen
// SPDX-License-Identifier: GPL-3.0-or-later

//! Locating the C readsb reference binary the differential test harness
//! compares against.

use std::env::{self, VarError};
use std::error::Error;
use std::fmt;
use std::fs;
use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};

/// The environment variable the Nix dev shell exports: the path to the C
/// readsb reference binary built by `flake.nix`'s `readsb-reference`
/// package (Task 01.12).
const ENV_VAR: &str = "OXIDE1090_READSB_REFERENCE";

/// The C readsb reference binary, resolved and confirmed executable.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reference {
    path: PathBuf,
}

impl Reference {
    /// Resolves the reference binary from `OXIDE1090_READSB_REFERENCE`.
    ///
    /// # Errors
    ///
    /// Returns [`ReferenceError`] when the variable is unset, is not
    /// valid Unicode, does not name a file that can be read, or names a
    /// file with no execute bit set.
    pub fn from_env() -> Result<Self, ReferenceError> {
        let value = match env::var(ENV_VAR) {
            Ok(value) => value,
            Err(VarError::NotPresent) => return Err(ReferenceError::NotSet { var: ENV_VAR }),
            Err(VarError::NotUnicode(_)) => {
                return Err(ReferenceError::NotUnicode { var: ENV_VAR });
            }
        };
        resolve(PathBuf::from(value))
    }

    /// The resolved, confirmed-executable path to the reference binary.
    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }
}

/// Confirms `path` can be read and has an execute bit set, independent of
/// how the caller obtained `path`.
fn resolve(path: PathBuf) -> Result<Reference, ReferenceError> {
    let metadata = fs::metadata(&path).map_err(|err| ReferenceError::NotFound {
        path: path.clone(),
        message: err.to_string(),
    })?;
    if metadata.permissions().mode() & 0o111 == 0 {
        return Err(ReferenceError::NotExecutable { path });
    }
    Ok(Reference { path })
}

/// Why [`Reference::from_env`] or the [`crate::Harness`] locator could not
/// resolve what they were asked for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReferenceError {
    /// The environment variable `var` is not set.
    NotSet {
        /// The name of the environment variable.
        var: &'static str,
    },
    /// The environment variable `var` is set but is not valid Unicode.
    NotUnicode {
        /// The name of the environment variable.
        var: &'static str,
    },
    /// `path` could not be read (does not exist, permission denied, ...).
    /// `message` is the underlying `io::Error`'s rendered text, captured
    /// as a `String` since `io::Error` itself is neither `Clone` nor
    /// `PartialEq`.
    NotFound {
        /// The path that could not be read.
        path: PathBuf,
        /// `io::Error`'s rendered message.
        message: String,
    },
    /// `path` exists but has no execute bit set for owner, group, or
    /// other.
    NotExecutable {
        /// The path that is not executable.
        path: PathBuf,
    },
    /// `path` exists but is not a directory, though one was required.
    NotADirectory {
        /// The path that is not a directory.
        path: PathBuf,
    },
    /// `path` exists but is not a regular file, though one was required.
    NotAFile {
        /// The path that is not a regular file.
        path: PathBuf,
    },
}

impl fmt::Display for ReferenceError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotSet { var } => write!(f, "{var} is not set"),
            Self::NotUnicode { var } => write!(f, "{var} is not valid Unicode"),
            Self::NotFound { path, message } => {
                write!(f, "reading {}: {message}", path.display())
            }
            Self::NotExecutable { path } => {
                write!(f, "{} is not executable", path.display())
            }
            Self::NotADirectory { path } => {
                write!(f, "{} is not a directory", path.display())
            }
            Self::NotAFile { path } => {
                write!(f, "{} is not a regular file", path.display())
            }
        }
    }
}

impl Error for ReferenceError {}

#[cfg(test)]
mod tests {
    use super::{ENV_VAR, ReferenceError, resolve};
    use std::fs::{self, Permissions};
    use std::os::unix::fs::PermissionsExt as _;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU64, Ordering};

    /// A scratch file under a fresh temp directory, removed when dropped.
    struct ScratchFile {
        path: PathBuf,
    }

    impl ScratchFile {
        fn new() -> Self {
            static COUNTER: AtomicU64 = AtomicU64::new(0);
            let id = COUNTER.fetch_add(1, Ordering::Relaxed);
            let path = std::env::temp_dir().join(format!(
                "oxide1090-difftest-reference-{}-{id}",
                std::process::id()
            ));
            fs::write(&path, b"not really a binary").expect("writing scratch file");
            Self { path }
        }

        fn set_mode(&self, mode: u32) {
            fs::set_permissions(&self.path, Permissions::from_mode(mode))
                .expect("setting scratch file permissions");
        }
    }

    impl Drop for ScratchFile {
        fn drop(&mut self) {
            let _ = fs::remove_file(&self.path);
        }
    }

    #[test]
    fn env_var_name_matches_the_documented_name() {
        assert_eq!(ENV_VAR, "OXIDE1090_READSB_REFERENCE");
    }

    #[test]
    fn resolve_accepts_an_executable_file() {
        let scratch = ScratchFile::new();
        scratch.set_mode(0o755);
        let reference = resolve(scratch.path.clone()).expect("executable file resolves");
        assert_eq!(reference.path(), scratch.path);
    }

    #[test]
    fn resolve_rejects_a_non_executable_file() {
        let scratch = ScratchFile::new();
        scratch.set_mode(0o644);
        assert_eq!(
            resolve(scratch.path.clone()),
            Err(ReferenceError::NotExecutable {
                path: scratch.path.clone()
            })
        );
    }

    #[test]
    fn resolve_reports_a_missing_path() {
        let missing = std::env::temp_dir().join("oxide1090-difftest-reference-does-not-exist");
        let err = resolve(missing.clone()).expect_err("missing path does not resolve");
        match err {
            ReferenceError::NotFound { path, .. } => assert_eq!(path, missing),
            other => panic!("expected NotFound, got {other:?}"),
        }
    }

    #[test]
    fn display_messages_are_non_empty_and_distinct() {
        let variants = [
            ReferenceError::NotSet { var: ENV_VAR },
            ReferenceError::NotUnicode { var: ENV_VAR },
            ReferenceError::NotFound {
                path: PathBuf::from("/tmp/missing"),
                message: "not found".to_owned(),
            },
            ReferenceError::NotExecutable {
                path: PathBuf::from("/tmp/not-executable"),
            },
            ReferenceError::NotADirectory {
                path: PathBuf::from("/tmp/not-a-directory"),
            },
            ReferenceError::NotAFile {
                path: PathBuf::from("/tmp/not-a-file"),
            },
        ];
        let rendered: Vec<String> = variants.iter().map(ToString::to_string).collect();
        for message in &rendered {
            assert_ne!(message.len(), 0);
        }
        for (i, a) in rendered.iter().enumerate() {
            for b in rendered.iter().skip(i + 1) {
                assert_ne!(a, b);
            }
        }
    }

    #[test]
    fn implements_std_error() {
        fn assert_error<E: std::error::Error>() {}
        assert_error::<ReferenceError>();
    }
}
