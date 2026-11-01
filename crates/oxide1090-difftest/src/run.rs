// Copyright (C) 2026 Fred Clausen
// SPDX-License-Identifier: GPL-3.0-or-later

//! Running one [`Invocation`] of a binary and capturing everything a
//! differential test can observe about it.

use std::collections::BTreeMap;
use std::error::Error;
use std::fmt;
use std::fs;
use std::io::{self, Write as _};
use std::os::unix::process::CommandExt as _;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use crate::capture::{Capture, FileEntry};
use crate::invocation::{Environment, Invocation};

/// How often [`run`] polls a child for exit while waiting out its
/// timeout. Short enough that a fast-exiting child (the common case: a
/// `--help` run, or a nonzero-exit error path) is not kept waiting for a
/// noticeable fraction of its own runtime.
const POLL_INTERVAL: Duration = Duration::from_millis(10);

/// Runs `binary` with `invocation`, capturing its exit status, stdout,
/// stderr, and a snapshot of `invocation.workdir` once it exits.
///
/// Stdout and stderr are read concurrently on dedicated threads, and
/// `invocation.stdin` (when present) is written on a third, so a child
/// that fills one pipe while this process is blocked on another cannot
/// deadlock the harness. `invocation.timeout` is enforced by polling
/// `Child::try_wait`; a child that has not exited by the deadline is
/// killed, and [`RunError::TimedOut`] is returned carrying whatever
/// stdout/stderr bytes had already been captured (no workdir snapshot is
/// taken in that case).
///
/// # Errors
///
/// See [`RunError`] for every way this can fail.
pub fn run(binary: &Path, invocation: &Invocation) -> Result<Capture, RunError> {
    let mut child = spawn(binary, invocation)?;

    let stdin_thread = match (child.stdin.take(), invocation.stdin.clone()) {
        (Some(mut handle), Some(bytes)) => Some(thread::spawn(move || handle.write_all(&bytes))),
        _ => None,
    };

    let stdout_handle = child.stdout.take().ok_or(RunError::MissingPipe {
        which: PipeKind::Stdout,
    })?;
    let stderr_handle = child.stderr.take().ok_or(RunError::MissingPipe {
        which: PipeKind::Stderr,
    })?;
    let stdout_thread = thread::spawn(move || read_to_end(stdout_handle));
    let stderr_thread = thread::spawn(move || read_to_end(stderr_handle));

    let outcome = wait_with_timeout(&mut child, invocation.timeout);

    // The reader threads finish once the child's pipes close, which
    // happens whether it exited on its own or was killed on timeout.
    let stdout = stdout_thread.join().unwrap_or_default();
    let stderr = stderr_thread.join().unwrap_or_default();
    if let Some(handle) = stdin_thread {
        // If the child never read its stdin (e.g. `--help`), this write
        // already failed with a broken pipe once the child exited; either
        // way the child has exited by now, so the join does not block.
        let _ = handle.join();
    }

    match outcome {
        WaitOutcome::Exited(exit_status) => {
            let files = snapshot_workdir(&invocation.workdir)
                .map_err(|(path, message)| RunError::Snapshot { path, message })?;
            Ok(Capture {
                exit_status,
                stdout,
                stderr,
                files,
            })
        }
        WaitOutcome::TimedOut => Err(RunError::TimedOut {
            timeout: invocation.timeout,
            stdout,
            stderr,
        }),
        WaitOutcome::WaitFailed(message) => Err(RunError::Wait { message }),
    }
}

/// Spawns `binary` with `invocation`'s arguments and working directory,
/// with stdout and stderr always piped and stdin piped only when
/// `invocation.stdin` is present (otherwise the child's stdin is
/// `/dev/null`, not inherited from this process).
fn spawn(binary: &Path, invocation: &Invocation) -> Result<Child, RunError> {
    let mut command = Command::new(binary);
    command
        .args(&invocation.args)
        .current_dir(&invocation.workdir)
        .stdin(if invocation.stdin.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if let Some(argv0) = &invocation.argv0 {
        command.arg0(argv0);
    }
    if let Environment::Exact(pairs) = &invocation.env {
        command.env_clear();
        command.envs(pairs.iter().map(|(name, value)| (name, value)));
    }
    command.spawn().map_err(|err| RunError::Spawn {
        binary: binary.to_path_buf(),
        message: err.to_string(),
    })
}

/// Reads `reader` to its end, returning whatever was read even if the
/// read was interrupted by the child being killed partway through.
fn read_to_end<R: io::Read>(mut reader: R) -> Vec<u8> {
    let mut buf = Vec::new();
    let _ = reader.read_to_end(&mut buf);
    buf
}

/// The result of waiting for a child to exit, with or without hitting the
/// timeout.
enum WaitOutcome {
    /// The child exited on its own within the timeout.
    Exited(ExitStatus),
    /// The child did not exit within the timeout and was killed.
    TimedOut,
    /// Polling the child's status itself failed.
    WaitFailed(String),
}

/// Polls `child` for exit at [`POLL_INTERVAL`] until it exits or
/// `timeout` elapses, killing and reaping it in the timeout case.
fn wait_with_timeout(child: &mut Child, timeout: Duration) -> WaitOutcome {
    let deadline = Instant::now() + timeout;
    loop {
        match child.try_wait() {
            Ok(Some(status)) => return WaitOutcome::Exited(status),
            Ok(None) => {
                if Instant::now() >= deadline {
                    let _ = child.kill();
                    let _ = child.wait();
                    return WaitOutcome::TimedOut;
                }
                thread::sleep(POLL_INTERVAL);
            }
            Err(err) => return WaitOutcome::WaitFailed(err.to_string()),
        }
    }
}

/// Walks `workdir` recursively and snapshots every file and symlink found
/// under it, keyed by its path relative to `workdir`. The error carries
/// the path that could not be read and `io::Error`'s rendered message.
fn snapshot_workdir(workdir: &Path) -> Result<BTreeMap<PathBuf, FileEntry>, (PathBuf, String)> {
    let mut files = BTreeMap::new();
    let mut directories = vec![workdir.to_path_buf()];
    while let Some(dir) = directories.pop() {
        let entries = fs::read_dir(&dir).map_err(|err| (dir.clone(), err.to_string()))?;
        for entry in entries {
            let entry = entry.map_err(|err| (dir.clone(), err.to_string()))?;
            let path = entry.path();
            let metadata =
                fs::symlink_metadata(&path).map_err(|err| (path.clone(), err.to_string()))?;
            if metadata.is_symlink() {
                let target = fs::read_link(&path).map_err(|err| (path.clone(), err.to_string()))?;
                files.insert(relative_to(workdir, &path), FileEntry::Symlink(target));
            } else if metadata.is_dir() {
                directories.push(path);
            } else {
                let bytes = fs::read(&path).map_err(|err| (path.clone(), err.to_string()))?;
                files.insert(relative_to(workdir, &path), FileEntry::Regular(bytes));
            }
        }
    }
    Ok(files)
}

/// Strips `base` from `path`. Falls back to `path` itself if `path` is
/// somehow not under `base`, which the walk in [`snapshot_workdir`] never
/// produces, but this avoids a panic if it ever did.
fn relative_to(base: &Path, path: &Path) -> PathBuf {
    path.strip_prefix(base)
        .map_or_else(|_err| path.to_path_buf(), Path::to_path_buf)
}

/// Which of the child's two output pipes [`RunError::MissingPipe`] names.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PipeKind {
    /// The child's stdout pipe.
    Stdout,
    /// The child's stderr pipe.
    Stderr,
}

impl fmt::Display for PipeKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Stdout => "stdout",
            Self::Stderr => "stderr",
        })
    }
}

/// Why [`run`] could not produce a [`Capture`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RunError {
    /// Spawning `binary` failed (not found, permission denied, the
    /// working directory does not exist, ...).
    Spawn {
        /// The binary that could not be spawned.
        binary: PathBuf,
        /// The underlying `io::Error`'s rendered message.
        message: String,
    },
    /// The child's stdout or stderr pipe was unexpectedly absent. [`run`]
    /// itself always requests both as piped, so this cannot happen
    /// through it; the variant exists so this type stays exhaustively
    /// matchable against any future caller that builds a `Child`
    /// differently.
    MissingPipe {
        /// Which pipe was missing.
        which: PipeKind,
    },
    /// The child did not exit within `timeout` and was killed. `stdout`
    /// and `stderr` hold whatever bytes had already been captured; no
    /// workdir snapshot is attempted.
    TimedOut {
        /// The timeout that elapsed.
        timeout: Duration,
        /// Bytes captured from stdout before the kill.
        stdout: Vec<u8>,
        /// Bytes captured from stderr before the kill.
        stderr: Vec<u8>,
    },
    /// Polling the child's exit status failed.
    Wait {
        /// The underlying `io::Error`'s rendered message.
        message: String,
    },
    /// Walking `workdir` after the child exited failed.
    Snapshot {
        /// The path that could not be read.
        path: PathBuf,
        /// The underlying `io::Error`'s rendered message.
        message: String,
    },
}

impl fmt::Display for RunError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Spawn { binary, message } => {
                write!(f, "spawning {}: {message}", binary.display())
            }
            Self::MissingPipe { which } => write!(f, "child's {which} pipe was not available"),
            Self::TimedOut { timeout, .. } => {
                write!(f, "child did not exit within {timeout:?} and was killed")
            }
            Self::Wait { message } => write!(f, "waiting for child to exit: {message}"),
            Self::Snapshot { path, message } => {
                write!(f, "snapshotting workdir at {}: {message}", path.display())
            }
        }
    }
}

impl Error for RunError {}

#[cfg(test)]
mod tests {
    use super::{RunError, run};
    use crate::{Environment, Invocation};
    use std::ffi::OsString;
    use std::fs;
    use std::path::{Path, PathBuf};
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::time::Duration;

    const SHELL: &str = "/bin/sh";
    const ENV: &str = "/usr/bin/env";

    fn unique_workdir(label: &str) -> PathBuf {
        static COUNTER: AtomicU64 = AtomicU64::new(0);
        let id = COUNTER.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "oxide1090-difftest-run-{label}-{}-{id}",
            std::process::id()
        ));
        fs::create_dir_all(&dir).expect("creating a scratch workdir");
        dir
    }

    fn shell_invocation(script: &str, workdir: PathBuf, stdin: Option<Vec<u8>>) -> Invocation {
        let mut invocation =
            Invocation::new(vec![OsString::from("-c"), OsString::from(script)], workdir);
        invocation.stdin = stdin;
        invocation.timeout = Duration::from_secs(5);
        invocation
    }

    #[test]
    fn argv0_reaches_the_child() {
        let mut invocation = shell_invocation("printf %s \"$0\"", unique_workdir("argv0"), None);
        invocation.argv0 = Some(OsString::from("viewadsb"));
        let capture = run(Path::new(SHELL), &invocation).expect("shell script should succeed");
        assert!(capture.exit_status.success());
        assert_eq!(capture.stdout, b"viewadsb");
    }

    #[test]
    fn argv0_defaults_to_the_binary_path() {
        let invocation =
            shell_invocation("printf %s \"$0\"", unique_workdir("argv0-default"), None);
        let capture = run(Path::new(SHELL), &invocation).expect("shell script should succeed");
        assert_eq!(capture.stdout, SHELL.as_bytes());
    }

    #[test]
    fn exact_environment_clears_everything_else() {
        let mut invocation = Invocation::new(Vec::new(), unique_workdir("env-exact"));
        invocation.env = Environment::Exact(vec![
            (OsString::from("ALPHA"), OsString::from("1")),
            (OsString::from("BETA"), OsString::from("two words")),
        ]);
        let capture = run(Path::new(ENV), &invocation).expect("env should succeed");
        assert!(capture.exit_status.success());
        let mut lines: Vec<&[u8]> = capture.stdout.split(|&byte| byte == b'\n').collect();
        lines.retain(|line| !line.is_empty());
        lines.sort_unstable();
        assert_eq!(lines, vec![&b"ALPHA=1"[..], &b"BETA=two words"[..]]);
    }

    #[test]
    fn empty_exact_environment_leaves_the_child_with_nothing() {
        let mut invocation = Invocation::new(Vec::new(), unique_workdir("env-empty"));
        invocation.env = Environment::Exact(Vec::new());
        let capture = run(Path::new(ENV), &invocation).expect("env should succeed");
        assert!(capture.exit_status.success());
        assert_eq!(capture.stdout, b"");
    }

    #[test]
    fn deterministic_environment_is_what_the_child_sees_by_default() {
        let invocation = Invocation::new(Vec::new(), unique_workdir("env-deterministic"));
        let capture = run(Path::new(ENV), &invocation).expect("env should succeed");
        let text = String::from_utf8(capture.stdout).expect("env output is UTF-8 here");
        let mut names: Vec<&str> = text
            .lines()
            .filter_map(|line| line.split_once('=').map(|(name, _)| name))
            .collect();
        names.sort_unstable();
        let mut expected = vec!["LC_ALL", "TZ"];
        if std::env::var_os("PATH").is_some() {
            expected.push("PATH");
        }
        expected.sort_unstable();
        assert_eq!(names, expected);
        assert!(text.lines().any(|line| line == "LC_ALL=C"));
        assert!(text.lines().any(|line| line == "TZ=UTC"));
    }

    #[test]
    fn inherited_environment_is_not_cleared() {
        let mut invocation = Invocation::new(Vec::new(), unique_workdir("env-inherit"));
        invocation.env = Environment::Inherit;
        let capture = run(Path::new(ENV), &invocation).expect("env should succeed");
        let text = String::from_utf8_lossy(&capture.stdout);
        assert!(
            text.lines().any(|line| line.starts_with("PATH=")),
            "inherited environment should keep PATH: {text}"
        );
    }

    #[test]
    fn stdin_is_passed_through_to_the_child() {
        let invocation = shell_invocation(
            "cat",
            unique_workdir("stdin"),
            Some(b"hello from the harness".to_vec()),
        );
        let capture = run(Path::new(SHELL), &invocation).expect("cat should succeed");
        assert!(capture.exit_status.success());
        assert_eq!(capture.stdout, b"hello from the harness");
    }

    #[test]
    fn files_written_to_the_workdir_are_captured() {
        let invocation = shell_invocation(
            "printf hi > out.txt; mkdir sub; printf nested > sub/inner.txt",
            unique_workdir("workdir-capture"),
            None,
        );
        let capture = run(Path::new(SHELL), &invocation).expect("shell script should succeed");
        assert!(capture.exit_status.success());
        assert_eq!(
            capture.files.get(Path::new("out.txt")),
            Some(&crate::FileEntry::Regular(b"hi".to_vec()))
        );
        assert_eq!(
            capture.files.get(Path::new("sub/inner.txt")),
            Some(&crate::FileEntry::Regular(b"nested".to_vec()))
        );
    }

    #[test]
    fn nonzero_exit_status_is_captured_not_treated_as_an_error() {
        let invocation = shell_invocation("exit 7", unique_workdir("nonzero-exit"), None);
        let capture = run(Path::new(SHELL), &invocation).expect("run reports the exit status");
        assert_eq!(capture.exit_status.code(), Some(7));
    }

    #[test]
    fn a_child_that_outlives_its_timeout_is_killed() {
        let mut invocation = shell_invocation("sleep 5", unique_workdir("timeout"), None);
        invocation.timeout = Duration::from_millis(100);
        let err = run(Path::new(SHELL), &invocation).expect_err("the child should time out");
        match err {
            RunError::TimedOut { timeout, .. } => {
                assert_eq!(timeout, Duration::from_millis(100));
            }
            other => panic!("expected TimedOut, got {other:?}"),
        }
    }

    #[test]
    fn missing_binary_reports_a_spawn_error() {
        let invocation = shell_invocation("true", unique_workdir("missing-binary"), None);
        let err = run(Path::new("/does/not/exist"), &invocation)
            .expect_err("a missing binary cannot spawn");
        match err {
            RunError::Spawn { binary, .. } => {
                assert_eq!(binary, PathBuf::from("/does/not/exist"));
            }
            other => panic!("expected Spawn, got {other:?}"),
        }
    }

    #[test]
    fn display_messages_are_non_empty() {
        let variants = [
            RunError::Spawn {
                binary: PathBuf::from("/bin/sh"),
                message: "boom".to_owned(),
            },
            RunError::MissingPipe {
                which: super::PipeKind::Stdout,
            },
            RunError::TimedOut {
                timeout: Duration::from_secs(1),
                stdout: Vec::new(),
                stderr: Vec::new(),
            },
            RunError::Wait {
                message: "boom".to_owned(),
            },
            RunError::Snapshot {
                path: PathBuf::from("/tmp/workdir"),
                message: "boom".to_owned(),
            },
        ];
        for variant in &variants {
            assert_ne!(variant.to_string().len(), 0);
        }
    }

    #[test]
    fn implements_std_error() {
        fn assert_error<E: std::error::Error>() {}
        assert_error::<RunError>();
    }

    #[test]
    fn pipe_kind_display_names_match_the_pipe() {
        assert_eq!(super::PipeKind::Stdout.to_string(), "stdout");
        assert_eq!(super::PipeKind::Stderr.to_string(), "stderr");
    }
}
