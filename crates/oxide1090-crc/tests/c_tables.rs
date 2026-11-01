// Copyright (C) 2026 Fred Clausen
// SPDX-License-Identifier: GPL-3.0-or-later

//! Compares the Rust CRC tables against the C reference's, using the
//! harness's `crc_dump` program (see `harness/README.md`).
//!
//! The Rust tables are rendered in `crc_dump`'s exact text format (both
//! `nfix` modes, headers included) and byte-compared with its output.
//!
//! Skipped, not failed, when `OXIDE1090_READSB_HARNESS` is unset, so
//! `cargo test` outside the Nix dev shell still passes. The skip is reported
//! with `eprintln!`, as the other differential tests do; an integration test
//! under `tests/` is test code end to end, so `clippy.toml`'s
//! `allow-print-in-tests` applies.

use std::fmt::{self, Write as _};
use std::fs;
use std::time::Duration;

use oxide1090_crc::{CRC_TABLE, CrcTables, ErrorCorrection, ErrorInfo, single_bit_syndromes};
use oxide1090_difftest::{Harness, Invocation, run};

/// One `# error_table` section: a line per entry,
/// `syndrome errors bit[0] bit[1]` (`crc_dump`'s `dump_table`).
fn render_table(out: &mut String, name: &str, table: &[ErrorInfo]) -> fmt::Result {
    writeln!(out, "# error_table {name}")?;
    for entry in table {
        writeln!(
            out,
            "{:06x} {} {} {}",
            entry.syndrome, entry.errors, entry.bit[0], entry.bit[1]
        )?;
    }
    Ok(())
}

/// One `# nfix` block (`crc_dump`'s `dump_mode`).
fn render_mode(out: &mut String, nfix: u8, correction: ErrorCorrection) -> fmt::Result {
    let tables = CrcTables::new(correction);

    writeln!(out, "# nfix {nfix}")?;

    writeln!(out, "# crc_table")?;
    for (byte, entry) in CRC_TABLE.iter().enumerate() {
        writeln!(out, "{byte:02x} {entry:06x}")?;
    }

    let syndromes = single_bit_syndromes();
    writeln!(out, "# single_bit_syndromes {}", syndromes.len())?;
    for (bit, syndrome) in syndromes.iter().enumerate() {
        writeln!(out, "{bit} {syndrome:06x}")?;
    }

    render_table(out, "short", tables.short_table())?;
    render_table(out, "long", tables.long_table())
}

fn render_rust() -> Result<String, fmt::Error> {
    let mut out = String::new();
    render_mode(&mut out, 1, ErrorCorrection::OneBit)?;
    render_mode(&mut out, 2, ErrorCorrection::TwoBit)?;
    Ok(out)
}

#[test]
fn rust_tables_match_crc_dump_byte_for_byte() {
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
    let program = harness.program("crc_dump").expect("locating crc_dump");

    let workdir =
        std::env::temp_dir().join(format!("oxide1090-crc-c-tables-{}", std::process::id()));
    fs::create_dir_all(&workdir).expect("creating a scratch workdir for crc_dump");
    let mut invocation = Invocation::new(Vec::new(), workdir.clone());
    invocation.timeout = Duration::from_secs(60);
    let capture = run(&program, &invocation).expect("running crc_dump");
    fs::remove_dir_all(&workdir).expect("removing the scratch workdir");

    assert!(
        capture.exit_status.success(),
        "crc_dump exit status: {:?}",
        capture.exit_status
    );
    let c_output = String::from_utf8(capture.stdout).expect("crc_dump output is UTF-8");
    let rust_output = render_rust().expect("rendering into a String cannot fail");

    if let Some((line, (c, rust))) = c_output
        .lines()
        .zip(rust_output.lines())
        .enumerate()
        .find(|(_, (c, rust))| c != rust)
    {
        panic!(
            "first difference at line {}:\n  C:    {c:?}\n  Rust: {rust:?}",
            line + 1
        );
    }
    assert_eq!(
        c_output.lines().count(),
        rust_output.lines().count(),
        "outputs agree on their common prefix but differ in length"
    );
    assert_eq!(c_output, rust_output);
}
