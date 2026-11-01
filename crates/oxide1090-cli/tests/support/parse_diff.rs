// Copyright (C) 2026 Fred Clausen
// SPDX-License-Identifier: GPL-3.0-or-later

//! Runs one argument vector through the C reference's real option parsing (`config_dump` with
//! `HARNESS_STAGE=parse`) and through `argp_parse` + `parse_opt`, and compares everything an
//! operator can see.
//!
//! Compared, per vector:
//!
//! - the exit status: C's against what the Rust outcome stands for (`Parsed` is 0 and goes on to the
//!   dump; `Failed` is 1 after readsb's two tail lines; `Exit(n)` is `n`; `Snip` is 0);
//! - for a successful parse, the `name=value` dump against `render_c_dump` of the parsed `Config`;
//! - stderr: the parse-time messages (everything before `invoked by:`, or for a failure before
//!   readsb's last two lines) against the Rust console, and the permuted and edited `argv` against
//!   the `invoked by:` line.
//!
//! This file is included by the test binaries that use it with `#[path]`, so a binary that does not
//! use it carries no dead code. The including binary declares `mod support;` for `c_dump`.

use std::ffi::OsString;
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use oxide1090_cli::{
    ArgpOutcome, BufferConsole, Config, Getopt, HostLimits, Ordering as ScanOrdering, Personality,
    argp_parse, parse_opt,
};
use oxide1090_difftest::{Environment, Harness, Invocation, run};

use crate::support::c_dump::render_c_dump;

/// What parsing `argv` left behind on the Rust side.
pub(crate) struct RustRun {
    pub(crate) config: Config,
    pub(crate) console: BufferConsole,
    pub(crate) outcome: ArgpOutcome,
    pub(crate) argv: Vec<Vec<u8>>,
}

/// `parseCommandLine`'s viewadsb pre-seed, minus the default connector (`after_parse` models it).
const fn viewadsb_preseed(config: &mut Config) {
    config.decode.viewadsb = true;
    config.net.net = true;
    config.net.net_only = true;
    config.decode.interactive = true;
    config.decode.quiet = true;
    config.net.net_connector_delay = 5_000;
}

/// Parses `argv` (including `argv[0]`) as readsb would: defaults, then `argp_parse` driving
/// `parse_opt`.
pub(crate) fn run_rust(argv: &[Vec<u8>]) -> RustRun {
    let mut console = BufferConsole::default();
    let argv0 = argv.first().map_or(&[][..], Vec::as_slice);
    let personality = Personality::from_argv0(argv0);
    let mut config = Config::defaults(personality, &HostLimits::detect(), &mut console);
    if personality == Personality::Viewadsb {
        viewadsb_preseed(&mut config);
    }
    let mut getopt = Getopt::new(argv.to_vec(), ScanOrdering::Permute);
    let outcome = argp_parse(
        &mut getopt,
        personality,
        &mut console,
        |key, arg, getopt, console| parse_opt(key, arg, &mut config, getopt, console),
    );
    RustRun {
        config,
        console,
        outcome,
        argv: getopt.argv().to_vec(),
    }
}

/// A description of the first line at which `actual` departs from `expected`.
pub(crate) fn first_difference(expected: &[u8], actual: &[u8]) -> String {
    let expected_text = String::from_utf8_lossy(expected);
    let actual_text = String::from_utf8_lossy(actual);
    let mut expected_lines = expected_text.split('\n');
    let mut actual_lines = actual_text.split('\n');
    let mut number = 1_usize;
    loop {
        match (expected_lines.next(), actual_lines.next()) {
            (Some(left), Some(right)) if left == right => number += 1,
            (None, None) => {
                return format!(
                    "same lines, different bytes ({} vs {})",
                    expected.len(),
                    actual.len()
                );
            }
            (left, right) => {
                return format!("line {number}:\n  c harness: {left:?}\n  rust:      {right:?}");
            }
        }
    }
}

fn scratch_dir() -> Result<PathBuf, String> {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let id = COUNTER.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!(
        "oxide1090-cli-parse-diff-{}-{id}",
        std::process::id()
    ));
    fs::create_dir_all(&dir).map_err(|err| format!("creating {}: {err}", dir.display()))?;
    Ok(dir)
}

/// The deterministic environment plus `HARNESS_STAGE=parse`.
fn parse_environment() -> Environment {
    let mut pairs = match Environment::deterministic() {
        Environment::Exact(pairs) => pairs,
        Environment::Inherit => Vec::new(),
    };
    pairs.push((OsString::from("HARNESS_STAGE"), OsString::from("parse")));
    Environment::Exact(pairs)
}

/// The byte offset of `invoked by: ` in a successful run's stderr.
///
/// The text ends with three lines: `invoked by: <argv>`, the `starting up.` line, and the version
/// line. The marker is looked for in the third from last. Normally that line starts with it, but a
/// message printed without a trailing newline (the `--uuid-file` errors) stays on the same line, so
/// the marker may follow it.
fn invoked_by_start(stderr: &[u8]) -> Option<usize> {
    let marker: &[u8] = b"invoked by: ";
    let ends: Vec<usize> = stderr
        .iter()
        .enumerate()
        .filter(|(_, byte)| **byte == b'\n')
        .map(|(index, _)| index)
        .collect();
    let invoked_end = *ends.get(ends.len().checked_sub(3)?)?;
    let line_start = ends
        .len()
        .checked_sub(4)
        .and_then(|index| ends.get(index))
        .map_or(0, |end| end + 1);
    let line = stderr.get(line_start..invoked_end)?;
    (0..line.len())
        .find(|&index| {
            line.get(index..)
                .is_some_and(|tail| tail.starts_with(marker))
        })
        .map(|index| line_start + index)
}

/// The `argv` as `print_commandline` writes it after `invoked by: `.
fn joined(argv: &[Vec<u8>]) -> Vec<u8> {
    argv.join(&b' ')
}

/// Splits C's stderr for a run that ended in `Error parsing ...`: everything before the last two
/// lines, and the text after `invoked by: ` on the last.
fn split_failure(stderr: &[u8]) -> Option<(&[u8], &[u8])> {
    let body = stderr.strip_suffix(b"\n")?;
    let invoked = body.iter().rposition(|byte| *byte == b'\n')? + 1;
    let before_invoked = stderr.get(..invoked - 1)?;
    let error_line = before_invoked
        .iter()
        .rposition(|byte| *byte == b'\n')
        .map_or(0, |position| position + 1);
    let line = body.get(invoked..)?.strip_prefix(b"invoked by: ")?;
    Some((stderr.get(..error_line)?, line))
}

/// Compares one argument vector. `Ok(None)` when C and Rust agree on everything listed in the
/// module documentation.
pub(crate) fn compare(harness: &Harness, argv: &[&str]) -> Result<Option<String>, String> {
    let program = harness
        .program("config_dump")
        .map_err(|err| format!("locating config_dump: {err}"))?;
    let workdir = scratch_dir()?;
    let mut invocation = Invocation::new(
        argv.iter().skip(1).map(OsString::from).collect(),
        workdir.clone(),
    );
    invocation.argv0 = argv.first().map(OsString::from);
    invocation.env = parse_environment();
    let capture = run(&program, &invocation)
        .map_err(|err| format!("running config_dump with {argv:?}: {err}"))?;
    drop(fs::remove_dir_all(&workdir));

    let rust_argv: Vec<Vec<u8>> = argv.iter().map(|arg| arg.as_bytes().to_vec()).collect();
    let rust = run_rust(&rust_argv);
    let c_code = capture.exit_status.code();
    let context = format!("{argv:?}");

    let expected_code = match rust.outcome {
        ArgpOutcome::Parsed | ArgpOutcome::Snip(_) => 0,
        ArgpOutcome::Failed => 1,
        ArgpOutcome::Exit(code) => i32::from(code),
    };
    if c_code != Some(expected_code) {
        return Ok(Some(format!(
            "{context}: exit status c {c_code:?}, rust {:?} (expected {expected_code}); \
             c stderr {:?}, rust console {:?}",
            rust.outcome,
            String::from_utf8_lossy(&capture.stderr),
            String::from_utf8_lossy(&rust.console.err),
        )));
    }

    match rust.outcome {
        ArgpOutcome::Exit(_) | ArgpOutcome::Snip(_) => {
            if capture.stderr != rust.console.err {
                return Ok(Some(format!(
                    "{context}: stderr {}",
                    first_difference(&capture.stderr, &rust.console.err)
                )));
            }
        }
        ArgpOutcome::Parsed => return Ok(compare_parsed(&context, &capture, &rust)),
        ArgpOutcome::Failed => return Ok(compare_failed(&context, &capture.stderr, &rust)),
    }
    Ok(None)
}

/// The checks for a vector that parsed: the dump, the messages, and the argv.
fn compare_parsed(
    context: &str,
    capture: &oxide1090_difftest::Capture,
    rust: &RustRun,
) -> Option<String> {
    let rendered = render_c_dump(&rust.config);
    if capture.stdout != rendered {
        return Some(format!(
            "{context}: dump {}",
            first_difference(&capture.stdout, &rendered)
        ));
    }
    let Some(start) = invoked_by_start(&capture.stderr) else {
        return Some(format!(
            "{context}: no `invoked by:` line in c stderr {:?}",
            String::from_utf8_lossy(&capture.stderr)
        ));
    };
    let (messages, tail) = capture.stderr.split_at(start);
    if messages != rust.console.err {
        return Some(format!(
            "{context}: messages {}",
            first_difference(messages, &rust.console.err)
        ));
    }
    let mut lines = tail.split(|byte| *byte == b'\n');
    let invoked = lines.next().unwrap_or_default();
    let expected_invoked = [&b"invoked by: "[..], &joined(&rust.argv)].concat();
    if invoked != expected_invoked {
        return Some(format!(
            "{context}: argv {}",
            first_difference(invoked, &expected_invoked)
        ));
    }
    let starting = lines.next().unwrap_or_default();
    let version = lines.next().unwrap_or_default();
    if !starting.ends_with(b" starting up.") || !version.starts_with(b"readsb version: ") {
        return Some(format!(
            "{context}: unexpected tail {:?}",
            String::from_utf8_lossy(tail)
        ));
    }
    None
}

/// The checks for a vector C rejected: the messages before the two tail lines, and the argv.
fn compare_failed(context: &str, stderr: &[u8], rust: &RustRun) -> Option<String> {
    let Some((messages, invoked)) = split_failure(stderr) else {
        return Some(format!(
            "{context}: c stderr has no tail: {:?}",
            String::from_utf8_lossy(stderr)
        ));
    };
    if messages != rust.console.err {
        return Some(format!(
            "{context}: messages {}",
            first_difference(messages, &rust.console.err)
        ));
    }
    let expected = joined(&rust.argv);
    if invoked != expected {
        return Some(format!(
            "{context}: argv {}",
            first_difference(invoked, &expected)
        ));
    }
    None
}

#[cfg(test)]
mod tests {
    use super::{invoked_by_start, split_failure};

    #[test]
    fn invoked_by_is_found_in_the_third_line_from_the_end() {
        let tail = b"invoked by: a\nstarting up.\nversion\n";
        assert_eq!(invoked_by_start(&[&b"x\n"[..], tail].concat()), Some(2));
        assert_eq!(invoked_by_start(tail), Some(0));
        assert_eq!(invoked_by_start(b"invoked by: a\nversion\n"), None);
        assert_eq!(
            invoked_by_start(b"invoked by: early\ninvoked by: a\nstarting up.\nversion\n"),
            Some(18)
        );
    }

    #[test]
    fn a_message_without_a_newline_may_precede_the_marker() {
        let stderr = b"ERRROR: x! (y)invoked by: a\nstarting up.\nversion\n";
        assert_eq!(invoked_by_start(stderr), Some(14));
    }

    #[test]
    fn a_failure_splits_into_messages_and_the_invoked_line() {
        let stderr = b"msg\nError parsing the given\ninvoked by: readsb --x\n";
        assert_eq!(
            split_failure(stderr),
            Some((&b"msg\n"[..], &b"readsb --x"[..]))
        );
        let only_tail = b"Error parsing the given\ninvoked by: readsb\n";
        assert_eq!(split_failure(only_tail), Some((&b""[..], &b"readsb"[..])));
    }
}
