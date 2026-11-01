// Copyright (C) 2026 Fred Clausen
// SPDX-License-Identifier: GPL-3.0-or-later

//! Runs a sequence through `decode_dump` and through the in-process
//! interpreter in lock step, and compares every block byte for byte.
//!
//! `decode_dump` is started once per sequence (a sequence is one process
//! because `!nfix` cannot change after the first frame). Its input is written
//! from a second thread and its output is read as it appears, so a sequence
//! of any length holds only the current block on either side. The comparison
//! has no tolerance and no normalisation: the `callsign` rule (the text up to
//! the first NUL, at most 8 bytes) is `decode_dump`'s own output format, which
//! the renderer reproduces.

use std::collections::BTreeMap;
use std::fmt;
use std::io::{BufRead, BufReader, Write};
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use super::coverage::Coverage;
use super::interp::Interpreter;

/// How many mismatches each sequence describes (all are counted).
const DETAILS_PER_SEQUENCE: usize = 20;

/// How many mismatches the final report lists.
pub(crate) const REPORTED_MISMATCHES: usize = 20;

/// The most `decode_dump` processes run at once.
const MAX_WORKERS: usize = 16;

/// One `decode_dump` program.
pub(crate) struct Sequence {
    pub(crate) name: String,
    pub(crate) input: String,
}

/// A sequence waiting to be built: building it is deferred so that the large
/// ones are not all held at once.
pub(crate) type Spec = Box<dyn Fn() -> Sequence + Send + Sync>;

/// One block that differs.
pub(crate) struct Mismatch {
    sequence: String,
    /// The 1-based line of the sequence's input that produced the block.
    line: usize,
    frame: String,
    /// The most recent value of each directive before the frame.
    context: String,
    difference: String,
}

impl fmt::Display for Mismatch {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{} (input line {}): frame {} [{}]: {}",
            self.sequence, self.line, self.frame, self.context, self.difference
        )
    }
}

/// What running one sequence found.
pub(crate) struct Outcome {
    name: String,
    /// Frame blocks compared.
    frames: usize,
    /// `error` lines compared.
    errors: usize,
    mismatches: usize,
    details: Vec<Mismatch>,
    coverage: Coverage,
    elapsed: Duration,
}

impl Outcome {
    fn summary(&self) -> String {
        format!(
            "{}: {} frames, {} error lines, {} mismatches, {:.1} s",
            self.name,
            self.frames,
            self.errors,
            self.mismatches,
            self.elapsed.as_secs_f64()
        )
    }
}

/// The totals of a whole run.
pub(crate) struct Summary {
    pub(crate) sequences: usize,
    pub(crate) frames: usize,
    pub(crate) errors: usize,
    pub(crate) mismatches: usize,
    /// The first mismatches, in sequence order.
    pub(crate) details: Vec<Mismatch>,
    pub(crate) coverage: Coverage,
}

/// The first differing line of two blocks.
fn first_difference(c: &[u8], rust: &[u8]) -> String {
    let c = String::from_utf8_lossy(c);
    let rust = String::from_utf8_lossy(rust);
    for (number, (c_line, rust_line)) in c.lines().zip(rust.lines()).enumerate() {
        if c_line != rust_line {
            return format!("line {}: C {c_line:?}, Rust {rust_line:?}", number + 1);
        }
    }
    format!(
        "C has {} lines, Rust has {}",
        c.lines().count(),
        rust.lines().count()
    )
}

/// Reads the next block (ended by a blank line) or `error` line of
/// `decode_dump`'s output into `chunk`; false at the end of the output.
fn read_chunk(reader: &mut impl BufRead, chunk: &mut Vec<u8>) -> bool {
    chunk.clear();
    loop {
        let before = chunk.len();
        let read = reader
            .read_until(b'\n', chunk)
            .expect("reading decode_dump's output");
        if read == 0 {
            return !chunk.is_empty();
        }
        if before == 0 && chunk.starts_with(b"error ") {
            return true;
        }
        if before > 0 && read == 1 {
            return true;
        }
    }
}

/// The text of a block's `frame` line.
fn frame_name(chunk: &[u8]) -> String {
    let text = String::from_utf8_lossy(chunk);
    text.lines()
        .next()
        .map(|line| line.strip_prefix("frame ").unwrap_or(line).to_owned())
        .unwrap_or_default()
}

/// The latest value of each directive seen so far.
#[derive(Default)]
struct Context(BTreeMap<String, String>);

impl Context {
    fn note(&mut self, line: &str) {
        let text = line.split('#').next().unwrap_or("").trim();
        if let Some(directive) = text.strip_prefix('!') {
            let mut tokens = directive.split_whitespace();
            if let Some(name) = tokens.next() {
                let value = tokens.next().unwrap_or("").to_owned();
                self.0.insert(name.to_owned(), value);
            }
        }
    }

    fn render(&self) -> String {
        self.0
            .iter()
            .map(|(name, value)| format!("{name} {value}").trim_end().to_owned())
            .collect::<Vec<_>>()
            .join(", ")
    }
}

/// Runs `sequence` through `decode_dump` (`program`, in `workdir`) and the
/// interpreter and compares the output.
pub(crate) fn run_sequence(program: &Path, workdir: &Path, sequence: &Sequence) -> Outcome {
    let started = Instant::now();
    let mut child = Command::new(program)
        .current_dir(workdir)
        .env_clear()
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        // `nfix 2` makes readsb print its table-building line here.
        .stderr(Stdio::null())
        .spawn()
        .expect("starting decode_dump");
    let mut stdin = child.stdin.take().expect("decode_dump's stdin");
    let stdout = child.stdout.take().expect("decode_dump's stdout");
    let mut reader = BufReader::with_capacity(1 << 20, stdout);
    let input = sequence.input.as_bytes();

    let mut outcome = Outcome {
        name: sequence.name.clone(),
        frames: 0,
        errors: 0,
        mismatches: 0,
        details: Vec::new(),
        coverage: Coverage::default(),
        elapsed: Duration::ZERO,
    };

    std::thread::scope(|scope| {
        // If decode_dump dies early the write fails; the read side reports it.
        scope.spawn(move || {
            let _ = stdin.write_all(input);
        });
        compare(&mut reader, sequence, &mut outcome);
    });

    let status = child.wait().expect("waiting for decode_dump");
    assert!(
        status.success(),
        "decode_dump exit status for {}: {status:?}",
        sequence.name
    );
    outcome.elapsed = started.elapsed();
    outcome
}

fn compare(reader: &mut impl BufRead, sequence: &Sequence, outcome: &mut Outcome) {
    let mut interpreter = Interpreter::new();
    let mut context = Context::default();
    let mut c_chunk = Vec::new();

    for (index, line) in sequence.input.lines().enumerate() {
        interpreter.out.clear();
        let frames_before = interpreter.frames;
        interpreter.apply(line);
        context.note(line);
        if interpreter.out.is_empty() {
            continue;
        }

        let have_c = read_chunk(reader, &mut c_chunk);
        let is_frame = interpreter.frames > frames_before;
        if is_frame {
            outcome.frames += 1;
            outcome.coverage.tally(&c_chunk);
        } else {
            outcome.errors += 1;
        }
        if !have_c || c_chunk != interpreter.out {
            outcome.mismatches += 1;
            if outcome.details.len() < DETAILS_PER_SEQUENCE {
                let difference = if have_c {
                    first_difference(&c_chunk, &interpreter.out)
                } else {
                    "decode_dump's output ended".to_owned()
                };
                outcome.details.push(Mismatch {
                    sequence: sequence.name.clone(),
                    line: index + 1,
                    frame: frame_name(&interpreter.out),
                    context: context.render(),
                    difference,
                });
            }
        }
        if !have_c {
            return;
        }
    }

    if read_chunk(reader, &mut c_chunk) {
        outcome.mismatches += 1;
        if outcome.details.len() < DETAILS_PER_SEQUENCE {
            outcome.details.push(Mismatch {
                sequence: sequence.name.clone(),
                line: sequence.input.lines().count(),
                frame: frame_name(&c_chunk),
                context: context.render(),
                difference: "decode_dump printed more blocks than the interpreter".to_owned(),
            });
        }
    }
}

/// Runs every spec, a few at a time, and merges the outcomes in spec order.
pub(crate) fn run_all(program: &Path, workdir: &Path, specs: &[Spec]) -> Summary {
    let next = AtomicUsize::new(0);
    let outcomes = Mutex::new(Vec::new());
    let workers = std::thread::available_parallelism()
        .map_or(1, usize::from)
        .min(MAX_WORKERS);
    std::thread::scope(|scope| {
        for _ in 0..workers {
            scope.spawn(|| {
                loop {
                    let index = next.fetch_add(1, Ordering::Relaxed);
                    let Some(build) = specs.get(index) else {
                        break;
                    };
                    let outcome = run_sequence(program, workdir, &build());
                    outcomes
                        .lock()
                        .expect("a worker panicked")
                        .push((index, outcome));
                }
            });
        }
    });
    let mut outcomes = outcomes.into_inner().expect("a worker panicked");
    outcomes.sort_by_key(|(index, _)| *index);

    let mut summary = Summary {
        sequences: outcomes.len(),
        frames: 0,
        errors: 0,
        mismatches: 0,
        details: Vec::new(),
        coverage: Coverage::default(),
    };
    for (_, outcome) in outcomes {
        eprintln!("  {}", outcome.summary());
        summary.frames += outcome.frames;
        summary.errors += outcome.errors;
        summary.mismatches += outcome.mismatches;
        summary.details.extend(outcome.details);
        summary.coverage.add(outcome.coverage);
    }
    summary.details.truncate(REPORTED_MISMATCHES);
    summary
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chunks_are_blocks_or_error_lines() {
        let mut reader = &b"error !bad\nframe 00\nscore 1\n\nframe 01\nscore 2\n\n"[..];
        let mut chunk = Vec::new();
        assert!(read_chunk(&mut reader, &mut chunk));
        assert_eq!(chunk, b"error !bad\n");
        assert!(read_chunk(&mut reader, &mut chunk));
        assert_eq!(chunk, b"frame 00\nscore 1\n\n");
        assert!(read_chunk(&mut reader, &mut chunk));
        assert_eq!(chunk, b"frame 01\nscore 2\n\n");
        assert!(!read_chunk(&mut reader, &mut chunk));
    }

    #[test]
    fn the_first_difference_names_the_line() {
        let text = first_difference(b"a=1\nb=2\n", b"a=1\nb=3\n");
        assert_eq!(text, "line 2: C \"b=2\", Rust \"b=3\"");
        assert_eq!(
            first_difference(b"a=1\n", b"a=1\nb=3\n"),
            "C has 1 lines, Rust has 2"
        );
    }

    #[test]
    fn the_context_keeps_the_latest_value_of_each_directive() {
        let mut context = Context::default();
        for line in ["!nfix 1", "00", "!fixdf 0 # why", "!nfix 2"] {
            context.note(line);
        }
        assert_eq!(context.render(), "fixdf 0, nfix 2");
    }
}
