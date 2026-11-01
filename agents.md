# AGENTS.md -- oxide1090 Workspace

This document is the always-on orientation for AI coding agents working
in the oxide1090 workspace. **Operational procedures are no longer
inlined here** -- they live as opencode skills (the shared ones are
installed at `~/.config/opencode/skills/` from fred's nixos config
repo; oxide1090-specific ones live in this repo's `.opencode/skills/`)
and are loaded on demand. This document gives you the map; the skills
give you the moves.

---

## Execution model

This repo uses the shared orchestration model. `autonomy-boundaries`
governs when to continue versus stop: the assigned scope is the
boundary, not a step count, and irreversible operations still need
explicit approval. `agent-orchestration-protocol` governs sub-agent
scoping, `plan-decomposition` governs turning plans into subtasks,
`plan-sequencing-discipline` governs the numbered plan set (ordering,
cross-plan dependencies, status at merge), and
`parallel-work-isolation` governs concurrent work.

**"Do task N" means all of task N, front to back, and nothing else.**
Do not stop between subtasks to ask permission for work that is
already in the plan. Do stop the moment a hard trigger fires -- see
`autonomy-boundaries` for the full list, and "When to Stop" below for
the oxide1090-specific ones.

Note what that declaration does. opencode discovers the shared skills
globally and loads them by description match, so their presence is not
opt-in. What this section opts into is **authority**: `agents.md` is
always-on core context and therefore outranks an on-demand skill, so
without this declaration this file would win any conflict.

If you want the older one-step-at-a-time cadence for a particular
session, say so in the prompt (`Step-by-step mode: ...`) and it takes
precedence for that session.

---

## Project Overview

oxide1090 is a Rust rewrite of [readsb](https://github.com/wiedehopf/readsb), the ADS-B /
Mode S decoder. It is a **drop-in replacement**: same command-line flags (with the `viewadsb`
argv[0] personality), same network protocols, same files on disk, and the same
persistent-state format, so a host can switch between C readsb and oxide1090 in either
direction without losing data. The binary is named `oxide1090` so it can be installed
alongside C readsb. The parity baseline is readsb commit
`6a8287d7ad275fd3663918c74e6a7c2765b06a7e` (v3.16.20); every task targets that commit, and the
C reference, built by the flake, is the oracle for all differential tests. Full rationale and
the durable decisions behind these constraints live in `Documents/MASTER_PLAN.md`, which every
agent must read before executing a task.

### Workspace layout

Only crates that exist right now. Each task that adds a first-party crate adds a row to this
table in the same commit.

| Crate                | Purpose                                                                                                                                     |
| -------------------- | ------------------------------------------------------------------------------------------------------------------------------------------- |
| `xtask`              | No external dependencies; logs via `oxide1090-log` (not production code).                                                                   |
| `oxide1090-conv`     | Checked/explicit numeric conversions (`ValueFrom`/`ApproxFrom`); in-house replacement for `conv2`.                                          |
| `oxide1090-tz`       | Pure-Rust TZif/POSIX `TZ` parsing matching glibc's `localtime_r`, for log timestamps.                                                       |
| `oxide1090-log`      | The workspace's only output path: leveled, category-gated stderr diagnostics plus a byte-exact stdout channel.                              |
| `oxide1090-difftest` | Differential harness: runs a binary (argv0, deterministic `Environment`), compares runs byte-exactly (normalisers), finds oracle `Harness`. |
| `oxide1090-cparse`   | C-locale `strtol`/`strtoul`/`strtod`/`atoi`/`atof` over `&[u8]`, matching glibc, plus the C float-to-int casts.                             |
| `oxide1090-cli`      | readsb's option tables (`readsb`/`viewadsb` personalities) and the byte-exact `--help`/`--usage` text generated from them.                  |
| `oxide1090`          | The `oxide1090` binary (`readsb` drop-in; `viewadsb` personality from `argv[0]`): `main` up to `configAfterParse`, `--snip`, `--structs`.   |
| `oxide1090-bits`     | Mode S bit-field extraction (`getbit`/`getbits`, const-generic and runtime), ME/MB field and message-length helpers.                        |
| `oxide1090-crc`      | Mode S CRC: byte-table checksum, eager 1-/2-bit syndrome tables, `diagnose`, and bit-error repair.                                          |
| Crate                   | Purpose                                                                                                                                     |
| ----------------------- | ------------------------------------------------------------------------------------------------------------------------------------------- |
| `xtask`                 | No external dependencies; logs via `oxide1090-log` (not production code).                                                                   |
| `oxide1090-conv`        | Checked/explicit numeric conversions (`ValueFrom`/`ApproxFrom`); in-house replacement for `conv2`.                                          |
| `oxide1090-tz`          | Pure-Rust TZif/POSIX `TZ` parsing matching glibc's `localtime_r`, for log timestamps.                                                       |
| `oxide1090-log`         | The workspace's only output path: leveled, category-gated stderr diagnostics plus a byte-exact stdout channel.                              |
| `oxide1090-difftest`    | Differential harness: runs a binary (argv0, deterministic `Environment`), compares runs byte-exactly (normalisers), finds oracle `Harness`. |
| `oxide1090-bits`        | Mode S bit-field extraction (`getbit`/`getbits`, const-generic and runtime), ME/MB field and message-length helpers.                        |
| `oxide1090-crc`         | Mode S CRC: byte-table checksum, eager 1-/2-bit syndrome tables, `diagnose`, and bit-error repair.                                          |
| `oxide1090-icao-filter` | Two-generation ICAO address hash filter (`add`/`test`/`expire`), table-for-table with readsb's `icao_filter.c`.                             |
| `oxide1090-modeac`      | Mode A/C: const Mode A to Mode C altitude tables (`mode_a_to_mode_c`/`mode_c_to_mode_a`), Mode A index packing, squawk conversion.          |
| Crate                     | Purpose                                                                                                                                     |
| ------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------- |
| `xtask`                   | No external dependencies; logs via `oxide1090-log` (not production code).                                                                   |
| `oxide1090-conv`          | Checked/explicit numeric conversions (`ValueFrom`/`ApproxFrom`); in-house replacement for `conv2`.                                          |
| `oxide1090-tz`            | Pure-Rust TZif/POSIX `TZ` parsing matching glibc's `localtime_r`, for log timestamps.                                                       |
| `oxide1090-log`           | The workspace's only output path: leveled, category-gated stderr diagnostics plus a byte-exact stdout channel.                              |
| `oxide1090-difftest`      | Differential harness: runs a binary (argv0, deterministic `Environment`), compares runs byte-exactly (normalisers), finds oracle `Harness`. |
| `oxide1090-bits`          | Mode S bit-field extraction (`getbit`/`getbits`, const-generic and runtime), ME/MB field and message-length helpers.                        |
| `oxide1090-crc`           | Mode S CRC: byte-table checksum, eager 1-/2-bit syndrome tables, `diagnose`, and bit-error repair.                                          |
| `oxide1090-icao-filter`   | Two-generation ICAO address hash filter (`add`/`test`/`expire`), table-for-table with readsb's `icao_filter.c`.                             |
| `oxide1090-modeac`        | Mode A/C: const Mode A to Mode C altitude tables (`mode_a_to_mode_c`/`mode_c_to_mode_a`), Mode A index packing, squawk conversion.          |
| `oxide1090-commb`         | Comm-B BDS inference and decoding: `decode_comm_b` scores nine candidate registers and stores the winner; port of `comm_b.c`.               |
| `oxide1090-modes-message` | The decoded `ModesMessage` (readsb `struct modesMessage`), its C enums with `as_c`, `NavModes`, and `AIS_CHARSET`.                          |
| `oxide1090-modes`         | Mode S frame-level decode: `Decoder` owns the CRC tables and ICAO filter; `decode` = `decodeModesMessage`, `score` = `scoreModesMessage`.   |
| `oxide1090-cpr`           | Compact Position Reporting: global `decode_cpr_airborne`/`decode_cpr_surface`, local `decode_cpr_relative`; port of `cpr.c`.                |

### Architecture, in one paragraph

Threads plus `epoll`, mirroring readsb's thread model (reader, decode, upkeep, json, globeJson,
globeBin, misc, apiUpdate, API workers); no async runtime. The event loop is built directly on
`rustix` (`epoll`, `eventfd`), not `mio`. Small, single-concern crates (prefix `oxide1090-`);
protocol codec crates do encode/decode only, no I/O. **Full crate dependency direction, the
thread model, and the stop conditions for upward dependencies are in the
`oxide1090-architecture` skill** (created once the first crates beyond `xtask` exist, and
grows as each task adds one).

---

## Non-Negotiable Rules

These are always-on. The expanded forms live in skills, but the headlines:

- `unsafe_code` is forbidden workspace-wide (denied via `[workspace.lints.rust]`). A crate
  that appears to need `unsafe` is a stop-and-ask, not a judgment call.
- Prefer clarity over cleverness.
- No public APIs without tests.
- No breaking changes without explanation.
- All observable behavior must be testable.
- **Byte-exact compatibility with the C reference is correctness.** A differential test that
  passes only with a loosened tolerance has not passed.
- **Correctness > performance > cleverness, and performance is a requirement, not a nicety.**
  oxide1090 must be as fast or faster than C readsb.
- AGENTS.md and skills are authoritative -- agents must not reinterpret, weaken, or "improve"
  rules.
- If a rule appears inconsistent with the codebase, stop and ask.
- Respect crate dependency boundaries.
- **No linking against C libraries**, with exactly one approved exception: libzstd, via the
  `zstd` crate against the system library the flake supplies through pkg-config. This
  exception is recorded in `deny.toml` and is not precedent for others.
- **Minimise external crates.** Where only a small slice of a crate would be used, write an
  in-house stand-in crate instead. Adding any new external crate is a stop-and-ask.
- **Panic-free production code**: `unwrap()` / `expect()` forbidden outside `#[cfg(test)]` /
  `tests/`. Enforced by the workspace lints in the root `Cargo.toml`
  (`[workspace.lints.clippy]`), which every first-party crate inherits.
- **No `println!` / `eprintln!` / `print!` / `eprint!` anywhere.** All output goes through
  `oxide1090-log` (from Task 01.9): leveled diagnostics on stderr and a separate, unleveled
  stdout channel. stdout is a byte-exact compatibility surface; stderr is not, but keeps
  readsb's wording for messages operators and tooling rely on. Enforced by the print lints plus `disallowed-methods` on
  `std::io::stdout`/`std::io::stderr` (`clippy.toml`). Test code may print (for example a
  visible skip message), per `allow-print-in-tests`.
- **Errors must be explicit, typed, and structured.** No `anyhow` anywhere, xtask
  included. Error variants are hand-written (`Display` +
  `std::error::Error`, no `thiserror`) and encode what went wrong, not what to do.
- **No `#[allow(dead_code)]` in production modules.** Acceptable only for test-only helpers
  and temporary refactors with an explicit TODO.
- **Every lint exception is a scoped `#[expect(lint, reason = "...")]`.** `allow_attributes`
  and `allow_attributes_without_reason` are both denied, so a bare `#[allow(...)]` fails the
  build.
- Every `.rs` file starts with the two-line header `// Copyright (C) <year> <author>` and
  `// SPDX-License-Identifier: GPL-3.0-or-later` (files ported from the C reference
  additionally carry that C file's original notices). Besides licensing, this keeps a file
  from starting with `#!`, which the shebang pre-commit hook would misread.

The `rust-best-practices` skill expands the panic/dead-code/cast rules. The
`oxide1090-numeric-conversions` skill expands the `as`-casts / `oxide1090-conv` policy.

---

## Skills you will need in this repo

| Skill | When it fires |
| ---------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `oxide1090-architecture` | Crate dependency changes, thread-model work, or a protocol crate that wants to do I/O. Defines the allowed dependency direction and the stop conditions for upward dependencies. |
| `oxide1090-bench-table` | Touching a benchmarked area. Names which bench file, bench IDs, and C counterpart to compare against (generic capture procedure lives in `performance-benchmarks`). |
| `oxide1090-extend-or-extract` | About to make something bigger rather than give it a home: a field only an outside reader needs, a branch on an already-long function, an extra parameter, a copied computation, a `too_many_lines` / `too_many_arguments` allow. |
| `oxide1090-module-cohesion` | Specialisation of the generic `module-cohesion` rule for this repo's crate layout; boundary table with neighbouring modules. |
| `oxide1090-numeric-conversions` | Numeric type conversions. `as_conversions` is denied outright; use `oxide1090-conv`. |
| `oxide1090-plan-status-lifecycle` | Changing task status in `MASTER_PLAN.md` or a `PLAN_NN_*.md` document, especially when a PR merges. Two-tables-agree invariant; merge is the `Complete` trigger. |
| `oxide1090-state-representation` | Specialisation of the generic `state-representation` rule. The wire/state-format stop condition: converting a `bool` must not change any byte of Beast, SBS, JSON, binCraft, or state output. |
| `oxide1090-task-activation` | Activating the next task from `MASTER_PLAN.md`. Reading list and decomposition heuristics specific to this repo (specialises `plan-decomposition`). |
| `oxide1090-wire-compat-docs` | Changing option, protocol, or output coverage, adding an intentional difference from C readsb (or a reproduced piece of C undefined behaviour), or closing one. Keeps `Documents/COMPAT_COVERAGE.md` and `Documents/COMPAT_GAPS.md` in sync in the same commit; `Verified` needs a named differential test; `GAP-NNN` IDs are never reused or deleted. |
| `autonomy-boundaries` | Executing a multi-step plan. Scope is the boundary, not a step count; irreversible operations need approval. |
| `agent-orchestration-protocol` | About to spawn sub-agents. Action classes, scope, prohibitions, stop conditions. Mandatory. |
| `plan-decomposition` | Turning a task stub into implementable subtasks. |
| `plan-sequencing-discipline` | Maintaining the numbered plan set: ordering, cross-plan deps, merge barrier, status at merge, index drift. |
| `parallel-work-isolation` | Running more than one implementation agent at once. Worktrees, foundation-first, merge-back. |
| `module-cohesion` | Generic one-concept-per-module rule (oxide1090 specifics in `oxide1090-module-cohesion`). |
| `state-representation` | Generic bool-to-enum rule (oxide1090 high-risk sites in `oxide1090-state-representation`). |
| `rust-best-practices` | Any Rust edit. Panic-free production, clippy maxed, no bypass. |
| `performance-benchmarks` | Generic before/after capture procedure and 15% regression threshold (used together with `oxide1090-bench-table`). |
| `flake-dev-shell-discipline` | About to need a system tool not in the dev shell. Add to `flake.nix`, stop, wait for `nix develop`. |
| `nix-best-practices` | Editing any `.nix` file. `nixfmt` / `statix` / `deadnix` must pass on the first commit. |
| `precommit-fix-loop` | When a commit is rejected by pre-commit hooks. |
| `commit-discipline` | Before any commit / PR. Atomic commits, conventional-commits format. |
| `testing-mandate` | Before declaring any task done. |
| `no-summary-documents` | Before creating any new markdown file (no `PHASE_X_SUMMARY.md`, no `IMPLEMENTATION_PROGRESS.md`, etc.). |
| `markdown-lint-discipline` | Before writing or editing any `.md` file. Common markdownlint pitfalls (MD031, MD040, table widths). |
| `flaky-tests-are-bugs` | A test fails sporadically. Root-cause it; no retries / `#[ignore]` / longer timeouts. |

---

## Crate-specific guidance (one-paragraph each)

The full architecture invariants live in the `oxide1090-architecture` skill (once it exists).
Quick reference for what exists today:

- **`xtask`** -- no external dependencies; logs via `oxide1090-log` (hand-rolled argument
  parsing, `std::process::Command`; no production code). Subcommands: `build`, `check`,
  `check-default`, `fmt-check`, `fmt`, `typos`, `markdown`, `lint`, `test`, `test-default`,
  `deny`, `machete`, `bench-compile`, `pc`, `ci`.
- **`oxide1090-conv`** -- zero-dependency crate replacing `conv2`: `ValueFrom`/`ValueInto`
  for checked, lossless-or-error conversion between primitive integer types (and the handful
  of integer -> float pairs that are exact); `ApproxFrom`/`ApproxInto` for scheme-selected
  rounding between floats and integers (and `f64 -> f32`); `ConvUtil` for inline
  `x.value_as::<T>()` / `x.approx_as::<T>()` / `x.approx_as_by::<T, Scheme>()` chaining. Houses
  the workspace's one sanctioned `as`-cast site (see `oxide1090-numeric-conversions`).
- **`oxide1090-tz`** -- zero-external-dependency (`oxide1090-conv` only) pure-Rust `TZif`
  (RFC 8536, versions 1-3) and POSIX `TZ` string parser: `TimeZone::from_env()` resolves the
  active zone once at startup matching glibc's `TZ` precedence (falling back to UTC and
  recording why via `FallbackReason` when nothing resolves), and `TimeZone::local()` converts a
  Unix timestamp to a non-allocating `LocalTime`, matching readsb's `localtime_r` +
  `strftime("%Y-%m-%d %T")` / `"%Z"` output for log timestamps (`oxide1090-log`, Task 01.9).
- **`oxide1090-log`** -- the workspace's only output path (`oxide1090-conv`, `oxide1090-tz`):
  leveled diagnostic macros (`error!`/`warn!`/`info!`/`debug!`/`trace!`, `_ts` variants with
  readsb's `[YYYY-MM-DD HH:MM:SS.mmm ZONE]` timestamp, `debug_cat!` gated by a `Category`
  mirroring readsb's `--debug` letters, `warn_rl!` through a `RateLimited` static) on stderr
  with journald `<N>` priority prefixes only when stderr is the journal (`JOURNAL_STREAM`),
  level selected once at startup by `init`/`init_from_env` (`OXIDE1090_LOG`, no CLI flag);
  plus `out::write`/`out::line`/`out::flush`, the separate, unleveled, byte-exact stdout
  channel, and `out::err_write`/`out::err_line`/`out::err_flush` for unleveled stderr text. A non-global `Logger` type backs the one global
  instance the macros route through, so tests inject a capture sink and a fixed clock/zone.
- **`oxide1090-difftest`** -- std-only harness for comparing the C readsb reference against
  oxide1090 (or the reference against itself): `Reference::from_env()` resolves
  `OXIDE1090_READSB_REFERENCE`, and `Harness::from_env()` resolves the C oracle program
  directory from `OXIDE1090_READSB_HARNESS` (`Harness::program(name)` names one program);
  `run(binary, &Invocation)` spawns a child with its stdin, stdout, and stderr handled on
  dedicated threads (so a full pipe cannot deadlock the harness) and a polled timeout,
  returning a `Capture` (exit status, stdout, stderr, and a snapshot of every file under the
  invocation's working directory). `Invocation::new(args, workdir)` defaults to a 10 s timeout,
  no stdin, the binary path as `argv0` (an `Option<OsString>` override selects a personality
  such as `viewadsb`), and `Environment::deterministic()` (`LC_ALL=C`, `TZ=UTC`, the current
  `PATH`; `Environment::Inherit` and `Environment::Exact` are the alternatives).
  `compare`/`compare_with` report the first byte-exact difference, with a `Normalise` hook to
  strip a known, acceptable difference before comparing; `LogTimestamps` (readsb's
  bracketed `log_with_timestamp` stderr prefix) and `VersionLine` (the `readsb version:` line)
  are the provided normalisers.
- **`oxide1090-cparse`** -- `oxide1090-conv` only: the C library's number parsers in the C
  locale (readsb never calls `setlocale`), over `&[u8]` read as a C string (ends at the first
  NUL). `strtol`/`strtoll`/`strtoul` take base 0 or `2..=36` (`0x`, `0b`, and leading-`0`
  prefixes as glibc reads them), `strtod` reads decimal (correctly rounded through
  `f64::from_str`), hex floats (rounded in-house, half-to-even), `inf`/`infinity`, and
  `nan`/`nan(...)`; `atoi`/`atol`/`atof` are the shorthands (`atoi` keeps the low 32 bits).
  Each returns `Parsed { value, consumed, range }`, where `consumed` is glibc's
  `endptr - nptr` and `Range` (`InRange`, `Overflow`, `Underflow`, `InvalidBase`) stands in
  for `errno` (`ERANGE` for both overflow directions, `EINVAL` for a bad base).
  `c_double_to_i32_trunc`/`c_double_to_i64_trunc` are the one home of the float-to-int casts C
  leaves undefined for NaN and out-of-range input, chosen by `cfg(target_arch)` (x86_64: `MIN`;
  aarch64: saturate, NaN -> 0). `tests/glibc_oracle.rs` checks every function against the C
  library through the `cparse_oracle` harness program on about 30,000 generated inputs.
- **`oxide1090-cli`** -- readsb's command-line parsing (`oxide1090-conv`, `oxide1090-cparse`):
  `parse_command_line` (readsb's `parseCommandLine`: a glibc-faithful `getopt_long` engine
  with argv permutation, the `argp.c` driver, and every option handler) and `after_parse`
  (`configAfterParse`) produce a typed `Config` of per-subsystem sections mirroring
  `struct _Modes`, with all messages written through an injectable `Console`. `READSB_OPTIONS`
  (136 rows, 129 named) and `VIEWADSB_OPTIONS` (19 rows, 16 named) transcribe `help.h` for the
  default build (no `ENABLE_*` SDR blocks); an `OptionRow` is `{ name, key: OptionKey, arg,
  flags: RowFlags, doc }`, where a row with no name is a header or doc line.
  `Personality::from_argv0` selects the table (`strstr(argv[0], "viewadsb")` over raw bytes) and
  supplies `prog_doc()` (the `Build options:` line is target-dependent) and
  `starting_up_name()`. `render_help(personality, basename)` and `render_usage(...)` reproduce
  `argp_help` and `argp_usage` byte for byte, with `argp_maxlen` giving the shared column width;
  `basename` is `cleanarg`, and `VERSION_STRING` is `readsb version: <crate version> oxide1090`.
  `tests/help_usage.rs` compares both renderers with the C reference's `--help`/`--usage` under
  ten `argv[0]` values.
- **`oxide1090`** -- the binary (`[[bin]] name = "oxide1090"`; `viewadsb` behaviour is chosen from
  `argv[0]` by `oxide1090-cli`, and `oxide1090-viewadsb` is the symlink name). It depends on
  `oxide1090-cli` and `oxide1090-log` only. `main` is readsb's `main` up to the end of
  `configAfterParse`: `--structs` as `argv[1]` prints `VERSION_STRING` to stderr and exits 0;
  otherwise `parse_command_line` (with `HostLimits::detect()` and `LogConsole`, which routes the
  parser's output to `oxide1090-log`'s `out`/`err` channels and `info_ts!`), then one
  `oxide1090-log` category per `--debug` letter that was given, then `after_parse`. Where C would
  call `modesInit`, it logs `runtime not yet implemented; exiting` and exits 1 (a recorded gap
  until Tasks 04 and 05). `--snip <level>` runs `snipMode` over stdin/stdout. `argv` is taken as
  raw bytes; `main` returns an `ExitCode` (no `process::exit`) after flushing both channels.
- **`oxide1090-bits`** -- depends only on `oxide1090-conv`: the port of readsb's `mode_s.h`
  `getbit`/`getbits` (1-based, MSB-first bit numbering). `getbit::<BIT, N>` /
  `getbits::<FIRST, LAST, N>` take const-generic positions over a `&[u8; N]` and reject an invalid
  range at compile time; `getbit_at` / `getbits_at` take computed positions and return a
  `BitRangeError`. Also `me_field` / `mb_field` (bytes 4..11 of a 14-byte frame, no indexing)
  and `modes_message_len_by_type`. No decode logic.
- **`oxide1090-crc`** -- depends only on `oxide1090-conv`: the port of readsb's `crc.c`.
  `modes_checksum(&[u8; 14], MessageBits)` returns the 24-bit syndrome via the const-computed
  `CRC_TABLE`; `CrcTables::new(ErrorCorrection)` eagerly builds the sorted, unique-syndrome 56-
  and 112-bit error tables (`Off` builds none; `TwoBit` takes about 55 ms in release, C about
  170 ms); `CrcTables::diagnose` returns `NO_ERRORS` for syndrome 0, `None` when absent or `Off`,
  else the `ErrorInfo` (`errors`, `bit: [i8; 2]`); `fix_bit_errors` applies it. The tables are
  exposed read-only (`short_table`/`long_table`) and checked against C's `crc_dump`. No decode
  policy (which DFs accept a fix is Task 03.8).
- **`oxide1090-icao-filter`** -- depends on `oxide1090-conv` and `oxide1090-log`: the port of
  readsb's `icao_filter.c` plus the private `addrHash`. `IcaoFilter::new()` / `add(u32)` /
  `test(u32) -> Membership` / `expire()` keep two linear-probe `u32` tables of `2^8`..`2^20`
  buckets, growing on `add` past a third full and shrinking on `expire` under a ninth full,
  with C's probe order and generation semantics, so an address stays `Present` for one to two
  `expire` calls. C quirks kept: `0xFFFF_FFFF` (the empty marker) always tests `Present` and
  counts toward occupancy without being stored; a resize drops the previous generation. No
  clock, no locking.
- **`oxide1090-modeac`** -- depends only on `oxide1090-conv`: the port of readsb's `mode_ac.c` and
  the Mode A helpers of `track.h`. `MODE_A_TO_C_TABLE` / `MODE_C_TO_A_TABLE` are the C tables,
  built at compile time by `const fn` and exposed read-only (checked entry-for-entry against a
  dump of the real C tables). `mode_a_to_mode_c` returns `INVALID_ALTITUDE` (-9999) in-band, as
  C does, and its table lookup ignores bits outside the 12 Mode A data bits (via
  `mode_a_to_index`); `internal_mode_a_to_mode_c` rejects them. `mode_c_to_mode_a` returns 0 for
  anything outside -12..=1267. 1280 Mode A codes are valid. Also `mode_a_to_index` /
  `index_to_mode_a`, `squawk_hex_to_dec` / `squawk_dec_to_hex`. No `decodeModeAMessage` (that is
  Task 03.9).
- **`oxide1090-commb`** -- depends on `oxide1090-bits`, `oxide1090-conv`, `oxide1090-log`, and
  `oxide1090-modes-message`: the port of readsb's `comm_b.c` except `checkAcasRaValid` (Task 06).
  `decode_comm_b(&mut ModesMessage) -> CommBFormat` is `decodeCommB`: it returns early (format
  `Unknown`) for `dr != 0` or `correctedbits > 0`, scores the nine candidates in C's order (empty
  response, BDS 1,0, 2,0, 3,0, 1,7, 4,0, 5,0, 6,0, 4,4) without storing, makes a tie at the top
  score `Ambiguous` (C has no tie-break, so BDS 5,0 and 6,0 can both reach 56), and re-runs a sole
  winner to store its fields. `candidate_scores(&ModesMessage) -> [i32; 9]` exposes the nine
  scores for the differential test. One module per register (`bds10` .. `bds60`, `empty`), each
  `fn(&mut ModesMessage, Store) -> i32` with a private `Store { Yes, No }` enum. Floats match C
  type for type (`float` is `f32`, `double` is `f64`, same narrowing points), with `tan`, `pow`,
  and `exp` from std (glibc libm); BDS 6,0 reads the DF20 altitude (`baro_alt*`) for its IAS/Mach
  check. The rejected-callsign line of `--debug=c` goes through `debug_cat!(Category::Callsign,
  ..)`. The `callsign[9..15]` bytes C leaves uninitialised are zero. Checked against C's
  `commb_dump` over 260,000 cases (`tests/c_commb.rs`).
- **`oxide1090-modes-message`** -- no dependencies: the decoded-message vocabulary of the decode
  layer, from `readsb.h` and `ais_charset.c`. `ModesMessage` has one public field per leaf of
  `struct modesMessage` (188, C order, C member names in `snake_case`, C-exact types; the three
  pointer members are omitted as runtime links owned by later stages), with nested `GroundSpeed`,
  `Accuracy`, `OpStatus`, and `Nav`. Its `Default` is the zeroed struct `netGetMM` returns, so
  `addrtype` is `AddrType::AdsbIcao` (0), not `Unknown`. The C enums (`DataSource`, `AddrType`,
  `AltitudeUnit`, `AirGround`, `SilType`, `CprType`, `HeadingType`, `CommBFormat`, `Emergency`,
  `NavAltitudeSource`, `TrackAngle`, and `DecodeResult` for `decodeModesMessage`'s 0/-1/-2) keep
  their C discriminants and expose `as_c()`; `NavModes(u8)` is the flag set. `int8_t` members
  stay `i8`; C `bool`s and one-bit bitfields are `bool`. Data only: no decode logic. The off-by-default
  `c-dump` feature (dev-dependencies only) adds `c_dump::render_fields`, which prints a message as
  the C harnesses' field dump (with a glibc-exact `%a` formatter, `format_hex_float`), for
  differential tests.
- **`oxide1090-modes`** -- depends on `oxide1090-bits`, `oxide1090-commb`, `oxide1090-crc`,
  `oxide1090-icao-filter`, `oxide1090-modeac`, and `oxide1090-modes-message`: the frame-level
  half of readsb's `mode_s.c`. `Decoder::new(ErrorCorrection, DecodeConfig)` builds the CRC tables
  eagerly and seeds the ICAO filter as `modesInit` does (`BADDR`); it owns both.
  `Decoder::decode(&mut ModesMessage, &mut DecodeStats) -> DecodeResult` is
  `decodeModesMessage`: per-DF CRC handling (address/parity, DF11 IID rules, DF17/18 diagnose and
  fix with the "address bits changed" filter rule), `fixDF17msgtype`, the `decode_all` control
  flow, the field decoding of every format (DF20/21 call `decode_comm_b`), the ICAO filter add,
  and the MLAT/garbage policy. `Decoder::score(&[u8; 14], validbits) -> i32` is
  `scoreModesMessage` (C's scores, not its comment's). `DecodeConfig` holds the five `Modes.*`
  switches decode reads as enums (`FixDf`, `DecodeAll`, `NetVerbatim`, `NetIngest`,
  `GarbagePorts`), with readsb's defaults; `Modes.nfix_crc` is the `ErrorCorrection`;
  `config_mut` changes it in place. `DecodeStats` carries `cpr_filtered`, written only by the
  airborne position decoder. `src/es/**` ports `decodeExtendedSquitter` (DF18 CF, `setIMF`) and
  every ES sub-decoder; `decode_mode_a_message` is `decodeModeAMessage`. `tests/c_decode.rs`
  compares about 1.6 million frames against `decode_dump` byte for byte.
- **`oxide1090-cpr`** -- depends only on `oxide1090-conv`: the port of readsb's `cpr.c`.
  `decode_cpr_airborne(even_lat, even_lon, odd_lat, odd_lon, latest: CprParity)` and
  `decode_cpr_surface(reflat, reflon, ..)` are the global decodes of an even/odd pair;
  `decode_cpr_relative(reflat, reflon, lat, lon, parity, kind: CprKind)` is the local decode of one
  message. Each returns `Result<(f64, f64), CprError>`: C writes its outputs only on success, so
  `CprError::Retry` (C `-1`) and `CprError::BadData` (C `-2`, global only) carry nothing else, and
  `as_c` gives the C code. Fields are `u32` (what `ModesMessage` holds) reinterpreted as C's `int`,
  so a field past 17 bits behaves as in C. The NL function is C's threshold ladder, ported
  literally (strict `<`, NaN gives 1); pure `f64` with only `floor`, `%` (`fmod`), and `abs`, no
  fused multiply-add, so results are bit-exact with C (`tests/c_sweep.rs` sends a million inputs
  through `cpr_sweep`). `(int)` of a non-finite or out-of-range double returns `i32::MIN`, as
  x86-64 does. No reference-position selection or range checks (tracking, Task 06).

---

## Development Environment & Verification

### Development environment

The Nix flake dev shell, entered via `direnv allow` (or `nix develop`), is the only supported
environment: it pins the Rust toolchain and every CI tool. The C readsb reference (flake
package `readsb-reference`, exported as `OXIDE1090_READSB_REFERENCE`) is the behavioural
oracle for differential tests.

### Build & test commands

| Command | Purpose |
| ----------------------------- | --------------------------------------------------------------------------------------- |
| `cargo xtask ci` | Full CI: `lint`, `deny`, `machete`, `build`, `test`, `bench-compile`, `check-default`, `test-default` |
| `cargo xtask test` | `cargo nextest run --workspace --all-features`, then `cargo test --workspace --doc --all-features` |
| `cargo xtask test-default` | The same two commands, without `--all-features` |
| `cargo xtask check` | `cargo clippy --workspace --all-targets --all-features -- -D warnings` |
| `cargo xtask check-default` | The same, without `--all-features` |
| `cargo xtask lint` | `check`, `fmt-check`, `typos`, `markdown`, in order |
| `cargo xtask fmt-check` / `fmt` | Check / apply `cargo fmt --all` |
| `cargo xtask deny` | `cargo deny --locked check` |
| `cargo xtask machete` | Detect unused dependencies |
| `cargo xtask bench-compile` | `cargo bench --workspace --no-run` |
| `cargo xtask pc` | `test`, then `machete` -- the pre-commit hook (enabled from Task 01.7 onward) |
| `cargo bench --workspace` | Run all benchmarks |

### Verification suite (mandatory before "done")

`cargo xtask ci` runs the full sequence. If any step fails, fix it. Don't ship around it. The
`testing-mandate` skill expands the "what done means" definition.

Pre-commit runs `cargo xtask pc` on every commit (from Task 01.7 onward).

### Tooling

- Nix devshell is the preferred environment (`nix develop` or `direnv allow`).
- Missing tools indicate an incomplete environment, not broken code. Don't work around
  missing tools by modifying logic. Full rule in the `flake-dev-shell-discipline` skill: add
  to `flake.nix`, then stop and wait for the user to run `nix develop`.

---

## Branch & Commit Workflow

- All implementation work happens on feature branches, never directly on `main`.
- Branch naming: `task-NN/short-description` (e.g. `task-01/foundation`,
  `task-02/cli-config`). One branch per task.
- Commits follow conventional-commits format. Plan-subtask commits reference the subtask
  number: `chore: 01.5 -- governance documents`. Combining multiple subtasks into one commit
  is acceptable under specific conditions; see `commit-discipline`.
- Each commit must leave the test suite (`cargo xtask test`) passing. No broken intermediate
  states.
- `--no-verify` is forbidden on commits. See `precommit-fix-loop` if a hook rejects.

---

## Working Modes

Agents may be instructed to operate in one of:

- **READ_ONLY_AUDIT** -- no code changes; find broken invariants, dead code,
  inconsistencies.
- **DESIGN_CRITIQUE** -- compare implementation to intended architecture; identify drift.
- **TEST_GAP_ANALYSIS** -- find missing test coverage; describe untested scenarios.
- **PATCH_PROPOSAL** -- describe intended changes; explain why correct; identify risks.
- **PATCH_IMPLEMENTATION** -- implement only the approved proposal; minimal diffs; update
  tests.

The orchestrator spawning sub-agents uses the more granular **READ-ONLY / CODE-REVIEW /
IMPLEMENTATION / COMMIT** action classes documented in `agent-orchestration-protocol`. Use
that when decomposing.

---

## Multi-Step Task Protocol

For tasks with ordered subtasks:

1. Read the entire task document before doing anything.
2. Reconcile the document against git before trusting it: check the current branch, whether
   it is pushed, and whether it is ahead of or behind the target branch -- recent commits may
   already implement steps the document still shows as open. A plan document records intent;
   only git records what actually landed. Where they disagree on *bookkeeping* -- a step done
   but still shown open -- git wins and the document gets corrected in passing (for
   `MASTER_PLAN.md` specifically, `oxide1090-plan-status-lifecycle` governs the status
   values). Where they disagree on *substance* -- the plan's technical premise no longer
   matches the code -- that is an `autonomy-boundaries` hard stop, not a correction.
3. Find the first incomplete step.
4. Execute it. Keep its scope exactly as written.
5. Run the verification suite -- confirm it passes.
6. Update the tracking document: mark the step complete, add a brief note.
7. Continue to the next step.

Each step must leave the test suite (`cargo xtask test`) passing before the next one starts --
a red suite is a full stop, not something to fix on the way past. `autonomy-boundaries`
governs when to continue and when to stop; the assigned scope is the boundary, not a step
count. Finish the task, then report.

Pre-existing bugs surfaced mid-task become numbered cleanup entries in the host task's plan
document -- the generic procedure is in `agent-orchestration-protocol`.

---

## Testing Philosophy (headlines)

Testing is first-class code. Tests must be hermetic, order-independent, focused on observable
behavior, written for humans first. Coverage target: 100% across crates. Duplication in tests
is acceptable if it improves clarity. Full mandate in `testing-mandate`; benchmark procedure
in `performance-benchmarks` + the oxide1090 catalog in `oxide1090-bench-table`; flake rules in
`flaky-tests-are-bugs`.

---

## Documentation Rules

- Do NOT create new markdown files by default. (See `no-summary-documents` for the full
  prohibition list.)
- Documentation must serve a clear, durable purpose.
- Propose documentation changes before creating files.
- Avoid duplicating information already present.

---

## AI-Specific Rules

- Do NOT invent APIs.
- Do NOT guess Mode S / ADS-B semantics or readsb behaviour.
- Do NOT silently change behavior.
- Do NOT refactor unrelated code.
- Do NOT create new markdown files unless explicitly requested.
- If intent is unclear, stop and ask.

---

## When to Stop

`autonomy-boundaries` carries the generic trigger list, including the rule that irreversible
operations need approval even when they are in scope. These are the oxide1090-specific
additions:

- Requirements are ambiguous, or behavior is unclear / under-specified.
- A change would weaken a stated invariant -- particularly the crate dependency direction or
  the compatibility bar against the C reference.
- You're tempted to "fill in" what a Mode S / ADS-B field or a readsb behaviour "probably"
  does. Read the C reference source at the parity commit, or the spec, or stop; do not guess.
- A sub-task requires modifying files outside its assigned scope.
- A plan document marks the task `TENTATIVE` or "needs maintainer approval".
- A differential test needs its tolerance loosened to pass. That is a red flag, not a fix.
- A change would alter any byte of any output relative to the C reference.

Note what is deliberately **not** on this list: "you feel unsure but think you can guess". It
is unfalsifiable -- an agent can always claim it, so it licenses stopping anywhere.
Uncertainty about *Mode S / ADS-B semantics or readsb behaviour* is a real stop (above); a
general feeling of unease about correct in-scope work is not.

Correctness > completeness > speed.
