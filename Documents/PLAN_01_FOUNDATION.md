# PLAN_01_FOUNDATION.md — Task 01: Foundation

## Goal

Stand up the oxide1090 repository so every later task lands into a fully governed, linted,
tested, and differentially-testable workspace: Nix dev shell, pre-commit, xtask, lint policy,
governance documents and skills, CI, the first in-house crate (`oxide1090-conv`), a build of
the C readsb reference, and the skeleton of the C-versus-Rust differential test harness.

No readsb functionality is ported in this task.

## Status

`Complete` (2026-10-31). Branch `task-01/foundation`, merged into local `main` at the
maintainer's direction before the GitHub repository existed; the CI workflows have not yet
run on GitHub.

## Execution Model

- Subtasks run **strictly sequentially**, in number order, on one checkout. Each is executed
  by one IMPLEMENTATION sub-agent, reviewed by the orchestrator (CODE-REVIEW), and committed by
  the orchestrator as one conventional commit (`chore: 01.N -- ...` / `feat: 01.N -- ...`).
- The `cargo xtask pc` pre-commit hook cannot pass until xtask exists, typos/markdownlint are
  configured (01.4), and the workspace has a library crate (doc tests error without one). 01.1
  therefore wires the Rust pre-commit module with `enableXtask = false`, and **01.7** flips it
  to `true` in the same commit that adds the first library crate.
- Subtasks 01.8-01.10 (logging) were inserted during execution, after 01.3, at the
  maintainer's request; the not-yet-started CI, reference, difftest, and spike subtasks were
  renumbered 01.11-01.14 accordingly.
- **Hard stops for the maintainer:**
  - After 01.1: the maintainer runs `direnv allow` (or `nix develop`) and confirms.
  - Before 01.11's workflows can run: the maintainer creates the GitHub repository
    `fredsystems/oxide1090` and adds the remote.
- Spike 01.14 results are recorded in this document's completion notes, not in new files
  (except the layout dumps, which are durable reference material).

## Cross-Cutting Decisions (fixed)

- Edition 2024. `rust-toolchain.toml` (standard filename) pins one exact stable version;
  `rust-version` in `[workspace.package]` equals that same version. One toolchain everywhere,
  so there is no separate MSRV check. Bumps are deliberate PRs.
- Every first-party crate: `publish = false`, `license = "GPL-3.0-or-later"` (inherited),
  `[lints] workspace = true`.
- Dependency entries: full `major.minor.patch`, alphabetical, declared in
  `[workspace.dependencies]` and inherited with `.workspace = true`.
- xtask has **zero dependencies**: hand-rolled argument parsing, `std::process::Command`.
- Use freminal (`~/GitHub/freminal`) as the structural template where noted, but never copy
  freminal-specific content (GUI, Windows, macOS, egui, fuzz, packaging).

## Subtasks

### 01.1 — Nix flake and dev shell — done 2026-10-31

**Scope:** `flake.nix`, `flake.lock`, `.envrc`, `rust-toolchain.toml`, `.gitignore`,
`.gitattributes`.

**What:**

- `flake.nix` modelled on `~/GitHub/freminal/flake.nix`, keeping only:
  - Inputs: `precommit` (`github:FredSystems/pre-commit-checks`), `nixpkgs`
    (`nixos-unstable`), `rust-overlay` (follows nixpkgs). Do **not** add `readsb-src` yet
    (01.12 does).
  - `systems = precommit.lib.supportedSystems` filtered to Linux systems only.
  - `checks.<system>.pre-commit-check` built exactly like freminal's: `mkBaseCheck` +
    `mkRustCheck { enableXtask = false; xtaskType = "pc"; }` + the inline `tombiHook`, merged
    by hand. `extraExcludes = [ "^Documents/reference/" ]`.
  - `devShells.<system>.default` and `devShells.<system>.ci` via a shared `mkShell` helper.
    Toolchain from `pkgs.rust-bin.fromRustupToolchainFile ./rust-toolchain.toml`.
    `ci` tools: the toolchain, `cargo-nextest`, `cargo-deny`, `cargo-machete`, `tombi`,
    `typos`, `markdownlint-cli2`, `pkg-config`, `zstd` (library + headers, for the approved
    libzstd exception), `pahole` (from `dwarves`, for 01.14). `default` = `ci` tools plus
    `rust-analyzer` and `cargo-llvm-cov`. shellHook identical to freminal's (pre-commit hook
    install + `alias pre-commit="pre-commit run --all-files"`).
  - `formatter` output = `nixfmt`.
  - No `packages`, `overlays`, or home-manager outputs.
- `rust-toolchain.toml`: `channel` = the exact version `rust-bin.stable.latest` resolves to at
  the locked nixpkgs/rust-overlay revision; `components = ["clippy", "rustfmt", "rust-src"]`.
- `.envrc`: `use flake .` (shebang `#!/usr/bin/env bash`, as freminal).
- `.gitignore`: `/target`, `.direnv/`, `result`, `result-*`, `.pre-commit-config.yaml`.
- `.gitattributes`: `* text=auto eol=lf`.

**Verification:** `nix flake check --no-build` succeeds; `nix develop .#ci -c cargo --version`
prints the pinned version; `nixfmt --check flake.nix`, `statix check`, `deadnix --fail` clean.

**Prohibitions:** no Cargo files; no `readsb-src` input; do not enable the xtask hook.

**Stop:** report files and verification output. Orchestrator then **stops for the maintainer
to run `direnv allow`**.

### 01.2 — Cargo workspace skeleton, lint policy, licence files — done 2026-10-31

**Scope:** `Cargo.toml`, `clippy.toml`, `rustfmt.toml`, `.cargo/config.toml`, `COPYING`,
`LICENSE`.

**What:**

- `COPYING` and `LICENSE`: copied byte-for-byte from `~/GitHub/readsb/` at the parity commit.
- Root `Cargo.toml`, a virtual manifest:
  - `[workspace]`: `resolver = "3"`, `members = []` (crates added by later subtasks).
  - `[workspace.package]`: `version = "0.1.0"`, `edition = "2024"`,
    `rust-version = "<same as rust-toolchain.toml>"`, `license = "GPL-3.0-or-later"`,
    `repository = "https://github.com/fredsystems/oxide1090"`,
    `description = "A drop-in Rust replacement for the readsb ADS-B decoder"`,
    `keywords = ["adsb", "mode-s", "readsb", "sdr", "aviation"]`,
    `categories = ["command-line-utilities", "aerospace"]`, `publish = false`.
  - `[workspace.dependencies]`: empty table.
  - `[workspace.lints.rust]`:

    ```toml
    unsafe_code = "forbid"
    missing_docs = "deny"
    missing_debug_implementations = "deny"
    unreachable_pub = "deny"
    unused_qualifications = "deny"
    unused_lifetimes = "deny"
    trivial_numeric_casts = "deny"
    rust_2018_idioms = { level = "deny", priority = -1 }
    ```

  - `[workspace.lints.clippy]`: freminal's table verbatim (groups `pedantic`, `nursery`,
    `cargo`, `all`, `style`, `correctness`, `suspicious`, `complexity`, `perf` at
    `deny`/priority -1; `unwrap_used`, `expect_used`, `cast_possible_truncation`,
    `cast_sign_loss`, `cast_possible_wrap` = deny; `multiple_crate_versions` and
    `cargo_common_metadata` = allow, each with freminal's justifying comment adapted), plus
    these additions, all `"deny"`:

    ```toml
    allow_attributes = "deny"
    allow_attributes_without_reason = "deny"
    as_conversions = "deny"
    dbg_macro = "deny"
    exit = "deny"
    get_unwrap = "deny"
    indexing_slicing = "deny"
    mem_forget = "deny"
    panic = "deny"
    panic_in_result_fn = "deny"
    print_stderr = "deny"
    print_stdout = "deny"
    string_slice = "deny"
    todo = "deny"
    unimplemented = "deny"
    unreachable = "deny"
    unwrap_in_result = "deny"
    ```

    Each addition gets a one-line comment stating why (e.g. `as_conversions`: all numeric
    conversions go through `oxide1090-conv`; `print_*`: output only through designated
    modules with a scoped `#[expect]`; `indexing_slicing`: hot-path exceptions need a
    recorded benchmark).
  - `[profile.release]`: `lto = "fat"`, `codegen-units = 1`, `panic = "abort"`.
  - `[profile.profiling]`: `inherits = "release"`, `debug = "full"`, `strip = "none"`.
  - `[profile.bench]`: `debug = "line-tables-only"` only (it already inherits `release`;
    Cargo ignores `panic` for bench and test profiles).
- `clippy.toml`: `allow-unwrap-in-tests`, `allow-expect-in-tests`, `allow-panic-in-tests`,
  `allow-indexing-slicing-in-tests`, `allow-print-in-tests`, `allow-dbg-in-tests` all `true`,
  with freminal's explanatory comment adapted.
- `rustfmt.toml`: `edition = "2024"`, `style_edition = "2024"`. Nothing else.
- `.cargo/config.toml`: `[alias] xtask = "run --package xtask --"`.

**Verification:** `cargo metadata --format-version 1 --no-deps` succeeds; `tombi lint
--error-on-warnings Cargo.toml clippy.toml rustfmt.toml .cargo/config.toml` clean.

**Prohibitions:** no crates; do not relax or reorder the freminal lint table; no lint
outside the lists above.

**Stop:** report files and verification output.

### 01.3 — xtask — done 2026-10-31

**Scope:** `xtask/Cargo.toml`, `xtask/src/**`, root `Cargo.toml` (`members` only),
`Cargo.lock`.

**What:**

- Crate `xtask`, edition 2024, `[lints] workspace = true`, **no dependencies**.
- Hand-rolled dispatch on `std::env::args()`: one positional subcommand, `--help` lists them.
  Unknown subcommand: message to stderr, exit code 2. Each subcommand runs its steps in order
  via `std::process::Command`, echoing each command line before running it, stopping at the
  first failure and propagating its exit status.
- Subcommands (alias in parentheses) and exact commands:

  | Subcommand              | Runs                                                                                      |
  | ----------------------- | ----------------------------------------------------------------------------------------- |
  | `build` (`b`)           | `cargo build --workspace --all-targets --all-features`                                    |
  | `check` (`c`)           | `cargo clippy --workspace --all-targets --all-features -- -D warnings`                    |
  | `check-default` (`cdf`) | `cargo clippy --workspace --all-targets -- -D warnings`                                   |
  | `fmt-check` (`fc`)      | `cargo fmt --all --check`                                                                 |
  | `fmt` (`f`)             | `cargo fmt --all`                                                                         |
  | `typos` (`ty`)          | `typos`                                                                                   |
  | `markdown` (`md`)       | `markdownlint-cli2 "**/*.md" "!target"`                                                   |
  | `lint` (`l`)            | `check`, `fmt-check`, `typos`, `markdown`                                                 |
  | `test` (`t`)            | `nextest run` then doc tests (exact lines below the table)                                |
  | `test-default` (`tdf`)  | the two `test` commands without `--all-features`                                          |
  | `deny` (`d`)            | `cargo deny --locked check`                                                               |
  | `machete` (`m`)         | `cargo-machete`                                                                           |
  | `bench-compile` (`bc`)  | `cargo bench --workspace --no-run`                                                        |
  | `pc`                    | `test`, then `machete`                                                                    |
  | `ci`                    | the sequence listed below the table                                                       |

  `test` runs `cargo nextest run --workspace --all-features --no-tests=pass`, then
  `cargo test --workspace --doc --all-features`. `ci` runs, in order: `lint`, `deny`,
  `machete`, `build`, `test`, `bench-compile`, `check-default`, `test-default`.

- Printing from xtask needs `print_stdout`/`print_stderr`: confine all output to one module
  (`xtask/src/report.rs`) carrying a module-level `#![expect(clippy::print_stdout,
  clippy::print_stderr, reason = "xtask is a developer CLI; this module is its only output
  path")]`. Exit codes via `std::process::ExitCode` returned from `main` (no
  `std::process::exit`).
- Unit tests: argument dispatch (every subcommand and alias resolves; unknown is rejected) and
  that `ci` expands to the documented sequence. Command plans are built as data
  (`Vec<Step>`) so they are testable without executing anything.
- Add `"xtask"` to workspace `members`.

**Verification:** `cargo xtask check`, `cargo xtask fmt-check`, `cargo xtask machete` pass;
the nextest half of `cargo xtask test` passes. Expected failures until later subtasks, to be
recorded: `deny` (no `deny.toml` until 01.4), `typos` and `markdown` (no config until 01.4),
the doc-test half of `test` (no library crate until 01.7).

**Prohibitions:** no dependencies in xtask; no `#[allow]`; no subcommands beyond the table.

**Stop:** report files and verification output.

### 01.4 — Repository hygiene configuration — done 2026-10-31

**Scope:** `deny.toml`, `typos.toml`, `.dictionary.txt`, `.markdownlint-cli2.yaml`,
`.tombi.toml`, `renovate.json`.

**What:**

- `deny.toml` from `~/GitHub/freminal/deny.toml`: licence allow-list reduced to `Apache-2.0`,
  `BSD-2-Clause`, `BSD-3-Clause`, `GPL-3.0-or-later`, `ISC`, `MIT`, `MPL-2.0`,
  `Unicode-3.0`, `Zlib`; same `[advisories]` (empty ignore, tracking-issue policy comment),
  `[bans] multiple-versions = "warn"`, `[sources]` section. Add a comment block recording the
  libzstd exception: `zstd`/`zstd-sys` are the only crates permitted to link a C library.
- `typos.toml` with freminal's `[files]`/`[default]` structure, no freminal words; seed
  `[default.extend-words]` only with words that actually trip `typos` in this repo now.
- `.dictionary.txt`: domain words that trip codespell now (e.g. `readsb`, `ADSB`, `ICAO`).
  Only add words that actually trigger.
- `.markdownlint-cli2.yaml`: copy freminal's verbatim.
- `.tombi.toml`: copy freminal's verbatim. (No `.taplo.toml`; tombi is the one TOML tool.)
- `renovate.json`: freminal's skeleton (`extends`, `lockFileMaintenance`, `enabledManagers`
  `nix`, `github-actions`, `cargo`; automerge split infra vs cargo) with **all**
  freminal-specific `packageRules` removed, plus one rule: `rtl-sdr-rs` never automerges.

**Verification:** `cargo xtask deny`, `cargo xtask lint`, `pre-commit run --all-files` pass.

**Prohibitions:** do not add licences beyond the list; no speculative dictionary words.

**Stop:** report files and verification output.

### 01.5 — Governance documents — done 2026-10-31

**Scope:** `opencode.json`, `agents.md`, `README.md`.

**What:**

- `opencode.json`: freminal's verbatim structure (`instructions: ["agents.md",
  "Documents/MASTER_PLAN.md"]`, `skills.paths`, `formatter` rustfmt edition 2024, the
  `command` block, the `agent` block), with the `verify` command updated to
  `cargo xtask ci`.
- `agents.md`: freminal's section order and every generic rule verbatim (execution model;
  "AGENTS.md and skills are authoritative"; panic-free production; typed errors, `anyhow`
  only in xtask; no `#[allow(dead_code)]`; branch and commit workflow; working modes;
  multi-step task protocol; testing philosophy; documentation rules; AI-specific rules; when
  to stop). Replace freminal-specific content with:
  - Project overview: what oxide1090 is, the parity baseline commit, workspace layout table
    (only crates that exist; updated by each task that adds one).
  - Non-negotiables adapted: "Byte-exact compatibility with the C reference is correctness";
    "Correctness > performance > cleverness, and performance is a requirement, not a
    nicety"; `unsafe_code` forbidden, a perceived need is a stop-and-ask; no C library
    linking except the approved libzstd exception; minimise external crates (prefer a small
    in-house crate when only a slice of a crate would be used; adding any external crate is a
    stop-and-ask); every lint exception is a scoped `#[expect(..., reason)]`.
  - Every `.rs` file starts with the two-line header `// Copyright (C) <year> <author>` and
    `// SPDX-License-Identifier: GPL-3.0-or-later` (ported files additionally carry the C
    file's notices). Besides licensing, this keeps a file from starting with `#!`, which the
    shebang pre-commit hook would misread.
  - When to stop, oxide1090 additions: do not infer what a Mode S / ADS-B field or a readsb
    behaviour "probably" does — read the C reference source at the parity commit or the
    spec; a differential test needs a tolerance to pass; a change would alter any byte of any
    output relative to the C reference.
  - Skills table: the shared global skills plus the oxide1090 skills from 01.6.
  - Verification: `cargo xtask ci`; pre-commit runs `cargo xtask pc`.
- `README.md`: one-paragraph description, licence statement, "drop-in replacement for readsb
  at commit `6a8287d`", how to enter the dev shell and run `cargo xtask ci`. Nothing else.

**Verification:** `cargo xtask markdown`, `typos`, `pre-commit run --all-files` pass.

**Prohibitions:** no other markdown files; do not weaken any rule copied from freminal.

**Stop:** report files and verification output.

### 01.6 — Repo-local skills — done 2026-10-31

**Scope:** `.opencode/skills/oxide1090-*/SKILL.md` (8 files), `agents.md` (skills table row
check only).

**What:** frontmatter exactly two keys (`name`, `description`), description shape
"Use ONLY when working in the oxide1090 repository AND ...". Skills:

1. `oxide1090-architecture` — crate dependency direction (foundations <- decode <- signal /
   protocols <- net / track <- outputs <- binary), thread model mirroring readsb, the rule
   that protocol crates do no I/O, and stop conditions for upward dependencies. Written
   against what exists after 01.7, with a "grows per task" note.
2. `oxide1090-bench-table` — empty catalogue table (area, bench file, bench IDs, C
   counterpart) plus the rule that every benchmarked area is compared against the C
   reference on identical input. Generic procedure stays in `performance-benchmarks`.
3. `oxide1090-extend-or-extract` — freminal's skill, renamed, freminal examples removed.
4. `oxide1090-module-cohesion` — specialisation of global `module-cohesion`, exemplar to be
   filled by the first crate with a multi-module layout; boundary table with neighbours.
5. `oxide1090-numeric-conversions` — freminal's skill rewritten around `oxide1090-conv`
   (API from 01.7), noting `as_conversions` is denied outright, `From` for lossless widening,
   and the hot-path benchmark stop condition. Keeps the "`usize -> u32` is not lossless"
   warning.
6. `oxide1090-plan-status-lifecycle` — freminal's skill adapted to this repo's numbering
   (task number = execution order, contiguous completed prefix, merge is the trigger, two
   tables agree).
7. `oxide1090-state-representation` — specialisation of global `state-representation`; the
   wire/state-format stop condition: converting a bool must not change any byte of Beast,
   SBS, JSON, binCraft, or state output.
8. `oxide1090-task-activation` — specialisation of
   `plan-decomposition`: reading list (MASTER_PLAN, the task stub, architecture skill, the C
   reference source files the task ports), heuristics (audit before implement; types before
   behaviour before output; every ported behaviour gets a differential test subtask; bench
   capture subtask against C for hot paths; compat-docs subtask once those docs exist).

**Verification:** `pre-commit run --all-files` passes; every skill listed in `agents.md`.

**Prohibitions:** no freminal GUI/Windows content; no skills beyond these eight.

**Stop:** report files and verification output.

### 01.7 — `oxide1090-conv` — done 2026-10-31

**Scope:** `crates/oxide1090-conv/**`, root `Cargo.toml` (`members`), `Cargo.lock`,
`agents.md` (workspace table row), `flake.nix` (`enableXtask = true` only).

**What:** the in-house replacement for `conv2`, covering exactly:

- `ValueFrom<Src>` / `ValueInto<Dst>` (blanket): checked, lossless-or-error conversion
  between all primitive integer types, and integer -> float only where exact
  (`u8/u16/u32/i8/i16/i32 -> f64`, `u8/u16/i8/i16 -> f32`). Integer pairs delegate to
  `TryFrom`; no `as`.
- `ApproxFrom<Src, Scheme>` / `ApproxInto<Dst, Scheme>`: float -> integer and wide integer
  -> float. Schemes (zero-sized types): `RoundToNearest` (ties away from zero, matching C
  `round()`), `RoundToNearestEven` (matching C `nearbyint()`/`rint()` in default rounding
  mode), `RoundToZero` (C cast truncation), `RoundDown` (`floor`), `RoundUp` (`ceil`).
  Float -> int checks NaN and range **after** rounding.
- `ConvUtil` extension trait: `value_as::<T>()`, `approx_as::<T>()` (`RoundToNearest`
  default), `approx_as_by::<T, S>()`.
- Error type `ConvError { NegOverflow, PosOverflow, NotANumber }` with hand-written
  `Display` and `std::error::Error`. `#[must_use]` where appropriate, `#[inline]` on all
  conversion functions.
- The float paths require `as` after the checks: confine to one private module carrying a
  module-level `#![expect(clippy::as_conversions, clippy::cast_possible_truncation,
  clippy::cast_sign_loss, clippy::cast_possible_wrap, clippy::cast_precision_loss,
  reason = "range-checked above; this module is the workspace's only sanctioned as-cast
  site")]`.
- Tests: every scheme at ties (±0.5, ±1.5, ±2.5), at each target type's bounds and one past
  them, NaN, ±infinity, -0.0; exhaustive `i8`/`u8`/`i16`/`u16` round trips. A divan or
  criterion bench is **not** added in this subtask.
- Header comment: GPL-3.0-or-later notice (new code, Fred Clausen).
- Add `crates/oxide1090-conv` to `members`; add a row to the `agents.md` workspace table.
- In `flake.nix`, set `enableXtask = true`: from this commit on, every commit runs
  `cargo xtask pc`.

**Verification:** `cargo xtask ci` passes; `pre-commit run --all-files` passes with the xtask
hook enabled.

**Prohibitions:** no dependencies; no conversions beyond those listed; no `as` outside the
designated module.

**Stop:** report files, test count, verification output. Orchestrator then asks the
maintainer to re-enter the shell (the hook set changed).

### 01.8 — `oxide1090-tz` — done 2026-10-31

**Scope:** `crates/oxide1090-tz/**`, root `Cargo.toml` (`members`), `Cargo.lock`, `agents.md`
(workspace table row).

**What:** pure-Rust local-time conversion so log timestamps can match readsb's
`localtime_r` + `strftime("%Y-%m-%d %T")` + `%Z` output without `unsafe` or libc.

- Zone source, resolved once at startup, matching glibc's precedence: `TZ` unset -> read
  `/etc/localtime`; `TZ` = `:path` or an absolute path -> that TZif file; `TZ` = a name ->
  `/usr/share/zoneinfo/<name>` (honour `TZDIR` if set); `TZ` = a POSIX TZ string (e.g.
  `CET-1CEST,M3.5.0,M10.5.0/3`) -> parsed directly; empty `TZ` or unreadable/invalid data ->
  UTC with abbreviation `UTC`.
- TZif parser for versions 1, 2, 3 (use the 64-bit v2+ data block when present), including
  the footer POSIX TZ string for instants after the last transition. Leap-second records are
  parsed and ignored (glibc `localtime_r` ignores them for `right/` zones only via the data;
  do not attempt leap-second adjustment).
- POSIX TZ string parser: `std offset [dst [offset] [,start[/time],end[/time]]]`, with the
  `Jn`, `n`, and `Mm.w.d` rule forms and quoted `<+03>`-style abbreviations.
- API: `TimeZone::from_env() -> TimeZone` (never fails; falls back to UTC and records why),
  `TimeZone::local(&self, unix_seconds: i64) -> LocalTime { year, month, day, hour, minute,
  second, utc_offset_seconds, abbreviation: &str }`, and a civil-from-days helper. No
  allocation in `local()`.
- Errors: hand-written `TzError` enum with `Display` and `std::error::Error`.
- Uses `oxide1090-conv` for every numeric conversion. No external dependencies.
- Tests: TZif files written as byte fixtures in the test module for at least
  `Europe/Berlin`, `America/New_York`, `Australia/Lord_Howe` (30-minute DST), `UTC`, and a
  v1-only file; POSIX strings with each rule form; transitions at the exact second boundary
  before and after; years far past the last transition (footer rule). A test, skipped when
  `/usr/share/zoneinfo` is absent, compares against the system zoneinfo for a sample of
  zones. A differential test against glibc is out of scope (no `unsafe`, no C).

**Verification:** `cargo xtask ci` passes.

**Prohibitions:** no dependencies beyond `oxide1090-conv`; no `unsafe`; no reading of the
zone on every call.

**Stop:** report files, test count, verification output.

### 01.9 — `oxide1090-log` — done 2026-10-31

**Scope:** `crates/oxide1090-log/**`, root `Cargo.toml` (`members`), `Cargo.lock`,
`agents.md` (workspace table row, plus the logging rule in Non-Negotiables).

**What:** the workspace's only output path. Two channels:

- **Diagnostic log (stderr).**
  - Levels `Error`, `Warn`, `Info`, `Debug`, `Trace`; macros `error!`, `warn!`, `info!`,
    `debug!`, `trace!` taking `format_args!`-style arguments. A disabled message costs one
    relaxed atomic load; arguments are not formatted.
  - Debug categories: a `Category` enum whose variants mirror readsb's `--debug` letters
    (`MODES_DEBUG_*` in `readsb.h` at the parity commit; read it, one variant per letter,
    named after the C constant) plus a `DevelDebug` group for `--devel` debug toggles added
    later. `debug!(Category::X, ...)` emits only when that category bit is enabled, regardless
    of level. Categories are an atomic bitmask set once at startup.
  - Level selection: `OXIDE1090_LOG` environment variable (`error|warn|info|debug|trace`,
    case-insensitive), default `info`. Invalid value: fall back to `info` and emit one
    `warn!` naming the bad value.
  - Line format: `<N>` journald priority prefix (`<3>` error, `<4>` warn, `<6>` info,
    `<7>` debug and trace), then, when the call site asks for it (the `_ts` macro variants,
    mirroring readsb's `log_with_timestamp`), the timestamp
    `[YYYY-MM-DD HH:MM:SS.mmm ZONE]` plus one space, in local time via `oxide1090-tz`, then the message.
    The time source is injectable (a `Clock` trait) so tests are deterministic.
  - Each line is formatted into a stack buffer (spill to heap only beyond 1 KiB) and written
    to stderr with a single `write_all` under a lock, so lines from different threads never
    interleave. Write errors are swallowed (logging must never fail the program).
  - `RateLimited` helper: a call-site static that emits at most once per configurable
    interval and reports how many messages were suppressed.
- **Program output (stdout).** `out::write(bytes)`, `out::line(format_args!)`,
  `out::flush()` for byte-exact program output (help text, `--raw`, `--show-only`, stats
  display). Not leveled, never prefixed. Buffered with an explicit flush.
- All `print_stdout` / `print_stderr` lint exceptions live in one private module with a
  module-level `#![expect(..., reason = "...")]`. No other crate in the workspace may print.
- Tests: format of every level and the timestamp variant with a fixed clock and fixed zone;
  disabled levels and categories do not evaluate arguments (use a side-effecting argument);
  concurrent writers produce whole lines only (write into an injectable sink); rate limiter
  counts suppressed messages; `OXIDE1090_LOG` parsing.
- `agents.md`: add the rule "No `println!`/`eprintln!`/`print!`/`eprint!` anywhere; use
  `oxide1090-log`. stdout is a byte-exact compatibility surface; stderr is not."

**Verification:** `cargo xtask ci` passes.

**Prohibitions:** no external dependencies; no global allocator assumptions; no CLI flag for
log level.

**Stop:** report files, test count, verification output.

### 01.10 — Move xtask onto `oxide1090-log` — done 2026-10-31

**Scope:** `xtask/**`, `Cargo.lock`.

**What:** delete `xtask/src/report.rs`; route every message through `oxide1090-log`
(`info!` for echoed command lines, `error!` for failures, `out::line` for `--help` usage).
xtask sets its level to `Info` at startup unless `OXIDE1090_LOG` overrides. Behaviour and
exit codes unchanged; existing tests still pass, plus one asserting `--help` output goes to
the stdout channel.

**Verification:** `cargo xtask ci` passes; `cargo xtask --help` and an unknown subcommand
behave as before.

**Prohibitions:** no subcommand or command-plan changes.

**Stop:** report files and verification output.

### 01.11 — CI workflows — done 2026-10-31

**Scope:** `.github/workflows/ci.yml`, `.github/workflows/security-audit.yml`.

**What:**

- `ci.yml`, triggers `pull_request` and `merge_group`, concurrency cancel per ref. All jobs
  run inside `nix develop .#ci` (Determinate Systems nix installer + magic-nix-cache, as in
  freminal), Linux x86_64 runners only:
  - `pre-commit`: `pre-commit run --all-files`.
  - `check`: `cargo xtask check` and `cargo xtask check-default`.
  - `test`: `cargo xtask test` and `cargo xtask test-default`.
  - `deny`: `cargo xtask deny`.
  - `bench-compile`: `cargo xtask bench-compile`.
  - `ci-success`: required aggregator, fails unless every job above succeeded (freminal's
    pattern, minus the merge-queue fast-path).
- `security-audit.yml`: adapted from freminal's (daily `cargo deny check advisories` with
  issue sync), run inside `nix develop .#ci`.
- Action versions pinned to the same refs freminal uses.

**Verification:** `pre-commit run --all-files` (includes `check-github-workflows`) passes.
Live run happens on the first PR once the maintainer has created the remote.

**Prohibitions:** no macOS/Windows/ARM legs; no coverage, fuzz, bench-trend, release, or
flake-update workflows.

**Stop:** report files and verification output.

### 01.12 — C readsb reference build — done 2026-10-31

**Scope:** `flake.nix`, `flake.lock`.

**What:**

- Input `readsb-src`: `github:wiedehopf/readsb/6a8287d7ad275fd3663918c74e6a7c2765b06a7e`,
  `flake = false`.
- `packages.<system>.readsb-reference`: `stdenv.mkDerivation` building with `make` using
  readsb's default feature set (no SDR libraries), `DISABLE_INTERACTIVE=no` (ncurses as a
  build input, to match a default build's option table), `OPTIMIZE="-g"` so layouts can be
  dumped, and `READSB_VERSION="3.16.20 wiedehopf git: 6a8287d"` overriding the Makefile's
  date/git-derived value so the build is reproducible. Build inputs: `zstd`, `zlib`,
  `ncurses`, `pkg-config`. Install `readsb` to `$out/bin`, plus `viewadsb` as a symlink.
- Dev shells export `OXIDE1090_READSB_REFERENCE` = path to that `readsb` binary.

**Verification:** `nix build .#readsb-reference`; `result/bin/readsb --help` exits 0;
`result/bin/readsb --version` prints the overridden version; `nix flake check --no-build`;
nix lints clean.

**Prohibitions:** do not patch readsb sources; do not enable SDR backends.

**Stop:** report files and verification output. Orchestrator asks the maintainer to
re-enter the shell (env var added).

### 01.13 — `oxide1090-difftest` skeleton — done 2026-10-31

**Scope:** `crates/oxide1090-difftest/**`, root `Cargo.toml` (`members`), `agents.md`
(workspace table row).

**What:** library crate (std only) that later tasks build on:

- `Reference::from_env()` reads `OXIDE1090_READSB_REFERENCE`; typed error if unset or not
  executable.
- `Invocation { args: Vec<OsString>, stdin: Option<Vec<u8>>, timeout: Duration, workdir:
  PathBuf }` and `run(binary, &Invocation) -> Result<Capture, DiffTestError>`; `Capture`
  holds exit status, stdout bytes, stderr bytes, and a snapshot of every file under
  `workdir` (relative path -> bytes). Timeout enforced by polling `try_wait`; the child is
  killed on timeout.
- `compare(&Capture, &Capture) -> Comparison`: byte-exact on exit status, stdout, stderr,
  and every file; a mismatch reports the first differing path and byte offset with a short
  hex context window. A `Normalise` hook trait exists for later tasks (no implementations
  yet).
- Integration test (skipped with a clear message when the env var is unset, so plain
  `cargo test` outside the dev shell still passes): runs the reference with `--help` and
  `--usage`, asserts exit 0 and non-empty stdout, and compares the reference against itself
  (must be identical).

**Verification:** `cargo xtask ci` passes inside the dev shell.

**Prohibitions:** no readsb behaviour ported; no external dependencies.

**Stop:** report files, test results, verification output.

### 01.14 — Spikes (feeds Tasks 03, 08, 09) — done 2026-10-31

**Scope:** scratch work only in `/tmp/opencode/oxide1090-spikes/`; the only repository
writes are `Documents/reference/c_layouts/*.txt`.

**What:**

1. **Float formatting parity.** A C program and a Rust program print the same 1,000,000
   deterministic pseudo-random `f64` values (including ties at 1-6 decimals, negatives,
   -0.0, very large and very small magnitudes) using readsb's formats: `%.0f`, `%.1f`,
   `%.2f`, `%.3f`, `%.6f`, `%.8f`, `%.9g` and the Rust `{:.N}` equivalents. Report
   whether outputs are identical and characterise every mismatch.
2. **C struct layouts.** Run `pahole` on `result/bin/readsb` (from 01.12) and save the output
   for `struct aircraft`, `struct binCraft`, `struct state`, `struct state_all`,
   `struct stateChunk`, `struct fourState`, `struct heatEntry`, `struct distCoords` to
   `Documents/reference/c_layouts/<struct>.txt` on x86_64. Note anything ABI-dependent that
   would differ on aarch64 (bitfield packing, padding, `long` sizes).

**Verification:** reports delivered; `pre-commit run --all-files` passes with the layout
files added.

**Prohibitions:** no workspace crate changes; no other repository files.

**Stop:** report findings. The orchestrator records them in this document's completion
notes and, if spike 1 finds mismatches, raises it with the maintainer before Task 03 is
activated (it affects the byte-exact JSON decision).

### 01.15 — Cleanup: log presentation on terminals — done 2026-10-31

Surfaced by the maintainer after 01.10 (commit `cc56212`): on an interactive terminal every
log line carries a raw `<N>` journald prefix, and xtask's usage text on error is logged one
`<3>` line at a time.

**Scope:** `crates/oxide1090-log/**`, `xtask/**`, `Cargo.lock`.

**What:**

- Emit the `<N>` priority prefix only when stderr is connected to the systemd journal:
  `JOURNAL_STREAM` is set to `<device>:<inode>` and matches the device and inode of
  `/proc/self/fd/2` (read with `std::fs::metadata` and `MetadataExt`; no `unsafe`). This is
  systemd's documented detection method. Decided once at initialisation and represented as
  an enum, `PriorityPrefix::{Journald, Omit}`, injectable into `Logger` for tests. Otherwise
  a line is just the (optionally timestamped) message, as readsb prints it.
- Add an unleveled stderr channel to `out` (`err_write`, `err_line`, `err_flush`) for
  multi-line usage text that belongs on stderr, mirroring readsb's usage-on-error output.
- xtask: accept `help` as a subcommand equivalent to `--help` (listed in the usage text). On
  no arguments, an unknown subcommand, or extra arguments, emit exactly one `error!` line,
  then the usage text through the stderr channel.
- Tests: prefix present with `Journald`, absent with `Omit`; `JOURNAL_STREAM` parsing
  (valid, malformed, mismatched device/inode); stderr channel writes raw bytes; xtask `help`
  parses; usage-on-error produces one error line plus raw usage text.

**Verification:** `cargo xtask ci`; `cargo xtask help` and `cargo xtask bogus` show no `<N>`
prefixes on a terminal.

**Prohibitions:** no change to log levels, categories, timestamp format, or the stdout
channel.

**Stop:** report files and verification output.

## Completion Notes

### 01.1 (commits `afce761`, `17854f4`, `06004e7`)

- Toolchain pinned to Rust 1.99.1 (`rust-bin.stable.latest` at the locked rust-overlay
  revision); `rust-version` matches.
- `cargo-llvm-cov` is built with `doCheck = false` in the default shell: its own test suite
  crashes on the locked nixpkgs (upstream packaging issue, cited in `flake.nix`).
  `rust-analyzer` comes from nixpkgs, default shell only.
- `.envrc` made executable and an empty `.dictionary.txt` added so the shared shebang and
  codespell hooks could run on the first commit.
- Fix `17854f4`: the pre-commit module's nixpkgs `cargo`/`clippy` (1.99.0) shadowed the
  pinned toolchain on `PATH`, breaking `cargo clippy`; the toolchain now comes first.
- Fix `06004e7`: the `mixed-line-ending` hook corrupted binary TZif fixtures; `/tests/fixtures/`
  is excluded from pre-commit and `*.tzif` is marked binary in `.gitattributes`.

### 01.2 (commit `b3670f3`)

- Lint tables, profiles, `clippy.toml` test exemptions, and licence files as specified. Every
  lint name and `clippy.toml` key was validated against clippy 1.99.1 in a throwaway crate.

### 01.3 (commit `ad47832`)

- Zero-dependency xtask; command plans are data and fully unit-tested (23 tests at the time).
- Every `.rs` file now starts with the SPDX header: a file beginning with `#![...]` was
  misread by the shebang hook. Recorded as a rule in `agents.md` (01.5).

### 01.4 (commit `2f96c21`)

- `Wirth` (readsb's author) and `flate` (`flate2`) are the only typos/codespell allowances.
  `.markdownlint-cli2.yaml` additionally ignores `.direnv/**` and `target/**`.

### 01.5 (commit `d526901`)

- `agents.md` follows freminal's section order with every generic rule kept; oxide1090
  additions as specified, including the output rule.

### 01.6 (commit `89bdeab`)

- Eight repo-local skills. `oxide1090-module-cohesion` deliberately leaves its exemplar
  unset until a crate establishes one.

### 01.7 (commit `7df1a97`)

- `oxide1090-conv`, 50 tests. Decisions: integer -> float and `f64 -> f32` approximations are
  implemented for `RoundToNearestEven` only (what the hardware conversion does); a trait's
  default scheme only applies through the explicit trait path, documented in the crate.
  `f64 -> f32` passes infinities through and reports overflow only for finite sources. The
  sanctioned `as` module expects four cast lints (`cast_possible_wrap` never fires there).
- The xtask pre-commit hook was enabled in this commit.

### 01.8 (commits `23d8215`, `b6cfc4c`)

- `redundant_pub_crate` (nursery) contradicts rustc's `unreachable_pub` for crate-internal
  items; resolved workspace-wide in favour of `unreachable_pub` (`23d8215`).
- `oxide1090-tz`, 63 tests. glibc precedence confirmed against `tzset.c`; default DST rule
  `M3.2.0,M11.1.0`. Zone resolution is a parametrised private function because `env::set_var`
  is `unsafe` in edition 2024. `LocalTime` fields are `i64` to avoid narrowing. On NixOS the
  zoneinfo database is `/etc/zoneinfo`, not `/usr/share/zoneinfo`; the system-zoneinfo test
  skips there unless `TZDIR` is set.

### 01.9 (commit `52ad744`)

- `oxide1090-log`, 44 tests at the time. readsb has no `MODES_DEBUG_*` constants at the
  parity commit; `Category` variants are named after the `Modes.debug_*` fields set by each
  `--debug` letter (28 letters; `v` sets `Modes.verbose` and is excluded).
- Writing through `io::Write` sidestepped the print lints, so `std::io::stdout` and
  `std::io::stderr` are now `disallowed-methods` in `clippy.toml`, permitted only in the
  crate's `stdio.rs`. Enforcement was demonstrated.
- `testing::{CaptureSink, FixedClock}` are public so later crates can assert on log output.

### 01.10 (commit `cc56212`)

- xtask's `report.rs` deleted; its modules reverted from `pub mod` to private `mod` now that
  `redundant_pub_crate` is allowed.

### 01.11 (commit `b1635c1`)

- Jobs run inside `nix develop .#ci` with Swatinem rust-cache; action refs pinned to
  freminal's. `actionlint` clean. Not yet exercised on GitHub (no remote).

### 01.12 (commit `e3a25a9`)

- The version override needs `makeFlagsArray` (plain `makeFlags` word-splits) and literal
  quotes inside the value, because the Makefile embeds `READSB_VERSION` in a quoted `-D`
  flag. `readsb --version` prints `readsb version: 3.16.20 wiedehopf git: 6a8287d`.

### 01.13 (commit `9429f99`)

- `oxide1090-difftest`, 27 tests; the integration test runs against the C reference in the
  dev shell. No dependency on `oxide1090-conv` was needed. Timeouts return the partial
  output; symlinks in a workdir are recorded, not followed; `compare` reports the first
  differing shared file plus every one-sided file.

### 01.14 (commit `a3247a2`)

- **Float formatting:** across 1,000,000 bit-identical `f64` values (ties at 0-6 decimals,
  subnormals, 1e-300..1e300, ADS-B magnitudes, signed zeros, infinities), Rust `{:.N}`
  matches glibc `%.Nf` exactly for N = 0, 1, 2, 3, 6, 8. The only difference is NaN: glibc
  prints `nan` / `-nan`, Rust prints `NaN`. readsb uses only `%f`-family formats (precisions
  0-8 and bare `%f`); `%g` and `%e` are not used. Consequence for Tasks 06-08: implement
  fixed-precision formatting with `{:.N}`, treat a NaN reaching a formatter as a bug, and no
  `%g` support is needed. Byte-exact JSON stands.
- **Struct layouts:** all eight structs found; sizes `aircraft` 2160, `binCraft` 112, `state`
  32, `state_all` 47 (packed), `stateChunk` 32, `fourState` 175 (packed), `heatEntry` 16,
  `distCoords` 16 bytes. Dumps in `Documents/reference/c_layouts/`. A cross-compiled
  aarch64 build of `state` / `state_all` produced identical layouts. Plain `char` is signed
  on x86_64 and unsigned on aarch64; it does not affect these layouts, and the Rust side
  uses `u8` for the character buffers.

### 01.15 (commit `c33a094`)

- Cleanup for a defect introduced by 01.9's specification: the `<N>` journald prefix was
  printed unconditionally. It is now emitted only when `JOURNAL_STREAM` matches fd 2,
  verified by running xtask as a transient systemd unit. Added an unleveled stderr channel;
  xtask accepts `help` and prints usage errors as one error line plus raw usage text.
- Review practice adopted: subtasks that change user-visible output are reviewed by running
  the commands and reading the literal output, not only the pass/fail result.

### Workspace state at the end of Task 01

- Crates: `xtask`, `oxide1090-conv`, `oxide1090-tz`, `oxide1090-log`, `oxide1090-difftest`.
- 216 tests (nextest) plus doc tests, all passing under `cargo xtask ci`.
