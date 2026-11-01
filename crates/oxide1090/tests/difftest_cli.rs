// Copyright (C) 2026 Fred Clausen
// SPDX-License-Identifier: GPL-3.0-or-later

//! Differential tests of the `oxide1090` binary against the C readsb reference
//! (`Documents/PLAN_02_CLI.md`, subtask 02.12).
//!
//! Every case runs both programs with the same command line, the same `argv[0]`, and
//! `Environment::deterministic()` (`LC_ALL=C`, `TZ=UTC`), each in its own fresh working directory.
//! The exit status, stdout, stderr and working-directory files must all be identical after the two
//! normalisers `LogTimestamps` and `VersionLine` (the version text differs by design). A case
//! passes `argv[0]` to both so the reference prints `Usage: oxide1090` when run as `oxide1090`,
//! which is the point.
//!
//! Skipped, not failed, when `OXIDE1090_READSB_REFERENCE` is unset, so `cargo test` outside the Nix
//! dev shell still passes. The skip is reported with `eprintln!`, which test code may do.
//!
//! # Exclusions
//!
//! - Any argument list that parses successfully **and** selects an input is not run, because the
//!   reference would start its runtime and connect, listen, or open a device: `--net`,
//!   `--device-type ifile`, `--device-type modesbeast`, `--device-type gnshulc`, and every
//!   viewadsb-personality list that parses (the viewadsb personality pre-seeds `--net`). Only
//!   failing viewadsb lists, and lists that end at the no-input exit as `readsb`, are run.
//! - `--write-json-globe-index` combined with a failure or with the no-input exit: the reference
//!   segfaults inside `cleanup_and_exit`. One test (`compat_gap_c_segfaults_after_write_json_globe_index`)
//!   asserts the known gap explicitly instead.
//! - `--structs` beyond its exit status and first line: the rest is not a compatibility surface
//!   (oxide1090's own structs are introduced by the tasks that add them).

#[cfg(test)]
#[path = "difftest_cli/support.rs"]
mod support;

#[path = "difftest_cli/errors.rs"]
mod errors;

#[path = "difftest_cli/gap.rs"]
mod gap;

#[path = "difftest_cli/help.rs"]
mod help;

#[path = "difftest_cli/no_input.rs"]
mod no_input;

#[path = "difftest_cli/parse_opt_errors.rs"]
mod parse_opt_errors;

#[path = "difftest_cli/permutation.rs"]
mod permutation;

#[path = "difftest_cli/snip.rs"]
mod snip;

#[path = "difftest_cli/structs.rs"]
mod structs;
