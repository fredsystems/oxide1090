// Copyright (C) 2026 Fred Clausen
// SPDX-License-Identifier: GPL-3.0-or-later

//! Runs one argument vector through the C reference's real `parseCommandLine` and
//! `configAfterParse` (`config_dump` with no `HARNESS_STAGE`) and through `parse_command_line` +
//! `after_parse`, and compares everything an operator can see.
//!
//! Compared, per vector:
//!
//! - the exit status: C's against the Rust outcome (`Run` is 0 after the dump; `Exit(n)` is `n`;
//!   `Snip` is 0);
//! - stdout: for a run that reaches the end, the `name=value` dump against `render_c_dump` of the
//!   final `Config`; otherwise whatever the parse printed there (`--help`, `--usage`);
//! - stderr, byte for byte after the difftest normalisers `LogTimestamps` and `VersionLine` have
//!   been applied to **both** sides: the defaults warnings, the parse messages, `invoked by:`, the
//!   `starting up.` and version lines, and everything `configAfterParse` prints.
//!
//! The reference crashes (SIGSEGV) in `cleanup_and_exit` on any failure after
//! `--write-json-globe-index`: a recorded gap oxide1090 does not reproduce. A vector where C is
//! killed by that signal and Rust exits 1 is reported as [`Verdict::KnownGap`], not as a mismatch.
//!
//! This file is included by the test binaries that use it with `#[path]`. The including binary
//! declares `mod support;` for `c_dump`.

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::fs;
use std::os::unix::process::ExitStatusExt as _;
use std::path::PathBuf;
use std::process::ExitStatus;
use std::sync::atomic::{AtomicU64, Ordering};

use oxide1090_cli::{
    AfterParse, BufferConsole, CommandLine, HostLimits, ParseEnv, PosixlyCorrect, after_parse,
    parse_command_line,
};
use oxide1090_difftest::{
    Capture, Environment, Harness, Invocation, LogTimestamps, Normalise as _, VersionLine, run,
};

use crate::support::c_dump::render_c_dump;

/// The signal that killed the reference in the `--write-json-globe-index` crash.
const SIGSEGV: i32 = 11;

/// The argument whose presence marks the reference's crash.
const GLOBE_INDEX: &str = "--write-json-globe-index";

/// How one vector compared.
pub(crate) enum Verdict {
    /// C and Rust agree on everything listed in the module documentation.
    Match,
    /// C crashed in the recorded `--write-json-globe-index` way and Rust exited 1.
    KnownGap,
    /// They differ; the text says where.
    Mismatch(String),
}

/// What the Rust side did with an argument vector.
pub(crate) struct RustEnd {
    /// The exit status the process would have.
    pub(crate) code: u8,
    /// The dump of the final configuration, when the run reached the end of `configAfterParse`.
    pub(crate) dump: Option<Vec<u8>>,
    /// Everything written to the console.
    pub(crate) console: BufferConsole,
}

/// Runs `parse_command_line` and `after_parse` on `argv`, with `host` and `env`.
pub(crate) fn run_rust(argv: &[Vec<u8>], host: &HostLimits, env: ParseEnv) -> RustEnd {
    let mut console = BufferConsole::default();
    let (code, dump) = match parse_command_line(argv.to_vec(), host, &env, &mut console) {
        CommandLine::Exit(code) => (code, None),
        CommandLine::Snip(_) => (0, None),
        CommandLine::Parsed(config) => match after_parse(*config, host, &mut console) {
            AfterParse::Exit(code) => (code, None),
            AfterParse::Run(config) => (0, Some(render_c_dump(&config))),
        },
    };
    RustEnd {
        code,
        dump,
        console,
    }
}

/// `env` for a process with `POSIXLY_CORRECT` unset.
pub(crate) const fn plain_env() -> ParseEnv {
    ParseEnv {
        posixly_correct: PosixlyCorrect::Unset,
    }
}

fn scratch_dir() -> Result<PathBuf, String> {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let id = COUNTER.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!(
        "oxide1090-cli-after-diff-{}-{id}",
        std::process::id()
    ));
    fs::create_dir_all(&dir).map_err(|err| format!("creating {}: {err}", dir.display()))?;
    Ok(dir)
}

/// A description of the first line at which `rust` departs from `c`.
fn first_difference(c: &[u8], rust: &[u8]) -> String {
    let c_text = String::from_utf8_lossy(c);
    let rust_text = String::from_utf8_lossy(rust);
    let mut c_lines = c_text.split('\n');
    let mut rust_lines = rust_text.split('\n');
    let mut number = 1_usize;
    loop {
        match (c_lines.next(), rust_lines.next()) {
            (Some(left), Some(right)) if left == right => number += 1,
            (None, None) => {
                return format!(
                    "same lines, different bytes ({} vs {})",
                    c.len(),
                    rust.len()
                );
            }
            (left, right) => {
                return format!("line {number}:\n  c harness: {left:?}\n  rust:      {right:?}");
            }
        }
    }
}

/// The Rust run as a [`Capture`], so the difftest normalisers apply to it as they do to C's.
fn rust_capture(end: &RustEnd) -> Capture {
    let mut stdout = end.console.out.clone();
    if let Some(dump) = &end.dump {
        stdout.extend_from_slice(dump);
    }
    Capture {
        exit_status: ExitStatus::from_raw(i32::from(end.code) << 8),
        stdout,
        stderr: end.console.err.clone(),
        files: BTreeMap::new(),
    }
}

/// Compares one argument vector (`argv[0]` first) as the module documentation describes, with
/// `POSIXLY_CORRECT` unset.
pub(crate) fn compare(harness: &Harness, argv: &[&str]) -> Result<Verdict, String> {
    compare_posixly(harness, argv, PosixlyCorrect::Unset)
}

/// [`compare`] with `POSIXLY_CORRECT` set in C's environment and in Rust's [`ParseEnv`], or not.
pub(crate) fn compare_posixly(
    harness: &Harness,
    argv: &[&str],
    posixly_correct: PosixlyCorrect,
) -> Result<Verdict, String> {
    let program = harness
        .program("config_dump")
        .map_err(|err| format!("locating config_dump: {err}"))?;
    let workdir = scratch_dir()?;
    let mut invocation = Invocation::new(
        argv.iter().skip(1).map(OsString::from).collect(),
        workdir.clone(),
    );
    invocation.argv0 = argv.first().map(OsString::from);
    if posixly_correct == PosixlyCorrect::Set {
        invocation.env = match invocation.env {
            Environment::Exact(mut pairs) => {
                pairs.push((OsString::from("POSIXLY_CORRECT"), OsString::from("1")));
                Environment::Exact(pairs)
            }
            Environment::Inherit => Environment::Inherit,
        };
    }
    let mut c = run(&program, &invocation)
        .map_err(|err| format!("running config_dump with {argv:?}: {err}"))?;
    drop(fs::remove_dir_all(&workdir));

    let rust_argv: Vec<Vec<u8>> = argv.iter().map(|arg| arg.as_bytes().to_vec()).collect();
    let env = ParseEnv { posixly_correct };
    let end = run_rust(&rust_argv, &HostLimits::detect(), env);
    let mut rust = rust_capture(&end);
    let context = format!("{argv:?}");

    let crashed_in_the_known_way =
        c.exit_status.signal() == Some(SIGSEGV) && argv.contains(&GLOBE_INDEX) && end.code == 1;
    if crashed_in_the_known_way {
        return Ok(Verdict::KnownGap);
    }

    if c.exit_status.code() != Some(i32::from(end.code)) {
        return Ok(Verdict::Mismatch(format!(
            "{context}: exit status c {:?} (signal {:?}), rust {}; c stderr {:?}, rust console {:?}",
            c.exit_status.code(),
            c.exit_status.signal(),
            end.code,
            String::from_utf8_lossy(&c.stderr),
            String::from_utf8_lossy(&end.console.err),
        )));
    }

    for capture in [&mut c, &mut rust] {
        LogTimestamps.normalise(capture);
        VersionLine.normalise(capture);
    }
    if c.stdout != rust.stdout {
        return Ok(Verdict::Mismatch(format!(
            "{context}: stdout {}",
            first_difference(&c.stdout, &rust.stdout)
        )));
    }
    if c.stderr != rust.stderr {
        return Ok(Verdict::Mismatch(format!(
            "{context}: stderr {}",
            first_difference(&c.stderr, &rust.stderr)
        )));
    }
    Ok(Verdict::Match)
}
