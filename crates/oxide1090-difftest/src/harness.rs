// Copyright (C) 2026 Fred Clausen
// SPDX-License-Identifier: GPL-3.0-or-later

//! Locating the directory of C oracle programs the differential tests
//! drive alongside the readsb reference binary.

use std::env::{self, VarError};
use std::fs;
use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};

use crate::reference::ReferenceError;

/// The environment variable the Nix dev shell exports: the directory
/// holding the C oracle programs built from the `harness/` sources.
const ENV_VAR: &str = "OXIDE1090_READSB_HARNESS";

/// The directory of C oracle programs, resolved and confirmed to exist.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Harness {
    dir: PathBuf,
}

impl Harness {
    /// Resolves the harness directory from `OXIDE1090_READSB_HARNESS`.
    ///
    /// # Errors
    ///
    /// Returns [`ReferenceError`] when the variable is unset, is not valid
    /// Unicode, does not name a path that can be read, or names something
    /// that is not a directory.
    pub fn from_env() -> Result<Self, ReferenceError> {
        locate(env::var(ENV_VAR))
    }

    /// The resolved harness directory.
    #[must_use]
    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// The path of the oracle program `name` in the harness directory.
    ///
    /// # Errors
    ///
    /// Returns [`ReferenceError`] when `name` cannot be read, is not a
    /// regular file, or has no execute bit set.
    pub fn program(&self, name: &str) -> Result<PathBuf, ReferenceError> {
        let path = self.dir.join(name);
        let metadata = fs::metadata(&path).map_err(|err| ReferenceError::NotFound {
            path: path.clone(),
            message: err.to_string(),
        })?;
        if !metadata.is_file() {
            return Err(ReferenceError::NotAFile { path });
        }
        if metadata.permissions().mode() & 0o111 == 0 {
            return Err(ReferenceError::NotExecutable { path });
        }
        Ok(path)
    }
}

/// Builds a [`Harness`] from the result of reading `ENV_VAR`, independent
/// of how the caller obtained it.
fn locate(value: Result<String, VarError>) -> Result<Harness, ReferenceError> {
    let dir = match value {
        Ok(value) => PathBuf::from(value),
        Err(VarError::NotPresent) => return Err(ReferenceError::NotSet { var: ENV_VAR }),
        Err(VarError::NotUnicode(_)) => return Err(ReferenceError::NotUnicode { var: ENV_VAR }),
    };
    let metadata = fs::metadata(&dir).map_err(|err| ReferenceError::NotFound {
        path: dir.clone(),
        message: err.to_string(),
    })?;
    if !metadata.is_dir() {
        return Err(ReferenceError::NotADirectory { path: dir });
    }
    Ok(Harness { dir })
}

#[cfg(test)]
mod tests {
    use super::{ENV_VAR, Harness, locate};
    use crate::ReferenceError;
    use std::env::VarError;
    use std::ffi::OsString;
    use std::fs::{self, Permissions};
    use std::os::unix::fs::PermissionsExt as _;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU64, Ordering};

    /// A scratch directory under the temp directory, removed when dropped.
    struct ScratchDir {
        path: PathBuf,
    }

    impl ScratchDir {
        fn new() -> Self {
            static COUNTER: AtomicU64 = AtomicU64::new(0);
            let id = COUNTER.fetch_add(1, Ordering::Relaxed);
            let path = std::env::temp_dir().join(format!(
                "oxide1090-difftest-harness-{}-{id}",
                std::process::id()
            ));
            fs::create_dir_all(&path).expect("creating scratch directory");
            Self { path }
        }

        fn write(&self, name: &str, mode: u32) {
            let file = self.path.join(name);
            fs::write(&file, b"not really a program").expect("writing scratch file");
            fs::set_permissions(&file, Permissions::from_mode(mode))
                .expect("setting scratch file permissions");
        }

        fn harness(&self) -> Harness {
            locate(Ok(self.path.display().to_string())).expect("scratch directory resolves")
        }
    }

    impl Drop for ScratchDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.path);
        }
    }

    #[test]
    fn env_var_name_matches_the_documented_name() {
        assert_eq!(ENV_VAR, "OXIDE1090_READSB_HARNESS");
    }

    #[test]
    fn locate_accepts_an_existing_directory() {
        let scratch = ScratchDir::new();
        assert_eq!(scratch.harness().dir(), scratch.path);
    }

    #[test]
    fn locate_reports_an_unset_variable() {
        assert_eq!(
            locate(Err(VarError::NotPresent)),
            Err(ReferenceError::NotSet { var: ENV_VAR })
        );
    }

    #[test]
    fn locate_reports_a_non_unicode_variable() {
        assert_eq!(
            locate(Err(VarError::NotUnicode(OsString::from("x")))),
            Err(ReferenceError::NotUnicode { var: ENV_VAR })
        );
    }

    #[test]
    fn locate_reports_a_missing_path() {
        let missing = std::env::temp_dir().join("oxide1090-difftest-harness-does-not-exist");
        let err = locate(Ok(missing.display().to_string())).expect_err("missing path");
        match err {
            ReferenceError::NotFound { path, .. } => assert_eq!(path, missing),
            other => panic!("expected NotFound, got {other:?}"),
        }
    }

    #[test]
    fn locate_rejects_a_file() {
        let scratch = ScratchDir::new();
        scratch.write("plain", 0o755);
        let file = scratch.path.join("plain");
        assert_eq!(
            locate(Ok(file.display().to_string())),
            Err(ReferenceError::NotADirectory { path: file })
        );
    }

    #[test]
    fn program_accepts_an_executable_file() {
        let scratch = ScratchDir::new();
        scratch.write("config_dump", 0o755);
        assert_eq!(
            scratch.harness().program("config_dump"),
            Ok(scratch.path.join("config_dump"))
        );
    }

    #[test]
    fn program_rejects_a_non_executable_file() {
        let scratch = ScratchDir::new();
        scratch.write("config_dump", 0o644);
        assert_eq!(
            scratch.harness().program("config_dump"),
            Err(ReferenceError::NotExecutable {
                path: scratch.path.join("config_dump")
            })
        );
    }

    #[test]
    fn program_rejects_a_directory() {
        let scratch = ScratchDir::new();
        fs::create_dir(scratch.path.join("subdir")).expect("creating subdirectory");
        assert_eq!(
            scratch.harness().program("subdir"),
            Err(ReferenceError::NotAFile {
                path: scratch.path.join("subdir")
            })
        );
    }

    #[test]
    fn program_reports_a_missing_file() {
        let scratch = ScratchDir::new();
        let err = scratch
            .harness()
            .program("cparse_oracle")
            .expect_err("missing program");
        match err {
            ReferenceError::NotFound { path, .. } => {
                assert_eq!(path, scratch.path.join("cparse_oracle"));
            }
            other => panic!("expected NotFound, got {other:?}"),
        }
    }
}
