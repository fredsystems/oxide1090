// Copyright (C) 2026 Fred Clausen
// SPDX-License-Identifier: GPL-3.0-or-later

//! The decode differential suite: `oxide1090-modes` against the C reference's
//! `decode_dump` harness (see `harness/README.md`), byte for byte.
//!
//! Every input is an ordered `decode_dump` program (configuration directives,
//! frames, `!icao`, `!expire`, `!remote`, `!timestamp`), because decode owns
//! the ICAO filter. Each program runs through `decode_dump` and through an
//! in-process interpreter of the same language driving `Decoder`, and the
//! blocks are compared with no tolerance and no normalisation. The inputs:
//!
//! - the configuration matrix: `nfix` 0/1/2 x `decode_all` x `fixdf` x
//!   `remote`, each cell once with its settings at the head and once changed
//!   mid-stream, over a generated mix of every downlink format (valid CRCs,
//!   one- and two-bit errors, format-bit errors, structured extended
//!   squitters, register-shaped Comm-B payloads, all-zero and truncated
//!   frames, Mode A/C, `!expire` ticks, timestamp changes);
//! - `verbatim` x `ingest` x `garbage` sequences with `!remote` changing;
//! - older mixes of the extended squitter families with configuration changes;
//! - scripted sweeps of one field at a time, including a dense grid of ground
//!   velocity components for the `sqrtf` / `atan2f` arithmetic and every one
//!   of the 65536 Mode A/C codes;
//! - the `sdre-rust-adsb-parser` raw frames (also with every one- and two-bit
//!   error) and Beast streams;
//! - the maintainer's capture, `tests/fixtures/capture.beast`, when present.
//!
//! Skipped, not failed, when `OXIDE1090_READSB_HARNESS` is unset, so `cargo
//! test` outside the Nix dev shell still passes. The skip is reported with
//! `eprintln!`; an integration test under `tests/` is test code end to end,
//! so `clippy.toml`'s `allow-print-in-tests` applies.

use std::fs;
use std::time::Instant;

use oxide1090_difftest::Harness;

/// Helpers live in a `cfg(test)` module so the test-code allowances of
/// `clippy.toml` (`expect`, indexing) apply to them.
#[cfg(test)]
mod support;

use support::coverage::assert_coverage;
use support::runner::{REPORTED_MISMATCHES, Spec, run_all};
use support::{corpus, generator, sweeps};

/// The fewest frames a run may compare: the suite's size is part of its
/// claim, so shrinking the generators below it fails.
const MIN_FRAMES: usize = 1_000_000;

#[test]
fn decode_matches_the_c_reference() {
    let harness = match Harness::from_env() {
        Ok(harness) => harness,
        Err(err) => {
            eprintln!(
                "skipping: OXIDE1090_READSB_HARNESS is not usable ({err}); \
                 enter the Nix dev shell (`direnv allow` / `nix develop`) to run this test"
            );
            return;
        }
    };
    let program = harness
        .program("decode_dump")
        .expect("locating decode_dump");

    let workdir =
        std::env::temp_dir().join(format!("oxide1090-modes-c-decode-{}", std::process::id()));
    fs::create_dir_all(&workdir).expect("creating a scratch workdir for decode_dump");

    let mut specs: Vec<Spec> = generator::specs();
    specs.extend(sweeps::specs());
    specs.extend(corpus::sdre_specs());
    specs.extend(corpus::capture_specs());

    let started = Instant::now();
    let summary = run_all(&program, &workdir, &specs);
    let elapsed = started.elapsed();
    fs::remove_dir_all(&workdir).expect("removing the scratch workdir");

    eprintln!(
        "c_decode: {} sequences, {} frames compared ({} error lines), {} mismatches, {:.1} s",
        summary.sequences,
        summary.frames,
        summary.errors,
        summary.mismatches,
        elapsed.as_secs_f64()
    );
    if summary.mismatches > 0 {
        let listed: Vec<String> = summary.details.iter().map(ToString::to_string).collect();
        panic!(
            "{} blocks differ from the C reference; the first {}:\n{}",
            summary.mismatches,
            REPORTED_MISMATCHES.min(listed.len()),
            listed.join("\n")
        );
    }
    assert!(
        summary.frames >= MIN_FRAMES,
        "the suite shrank to {} frames",
        summary.frames
    );
    assert_coverage(&summary.coverage);
}
