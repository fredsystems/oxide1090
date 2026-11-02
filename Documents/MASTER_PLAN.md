# MASTER_PLAN.md — oxide1090 Roadmap

## Overview

oxide1090 is a Rust rewrite of [readsb](https://github.com/wiedehopf/readsb), the
ADS-B / Mode S decoder. It is a **drop-in replacement**: same command-line flags (with the
`viewadsb` argv[0] personality), same network protocols, same files on disk, and the same
persistent-state format, so a host can switch between C readsb and oxide1090 in either
direction without losing data. It must be as fast or faster than C readsb.

Agents executing any task MUST read this document first. All tasks are governed by `agents.md`
and the skills it lists.

## Durable Decisions

These were decided before Task 01 and are not re-litigated by individual tasks. Changing one is
a maintainer decision recorded here first.

### Identity and licence

- Project and repository: `oxide1090`, at `github.com/fredsystems/oxide1090`.
- Licence: GPL-3.0-or-later, same as readsb. The port is a derivative work: every Rust module
  ported from a C file carries that C file's copyright notices (antirez BSD, Oliver Jowett,
  FlightAware, Mictronics, wiedehopf, and others) in its header comment. `COPYING` and `LICENSE`
  are copied verbatim from readsb.
- MIT-licensed code from `sdre-rust-adsb-parser` (same author) may be incorporated.
- MPL-2.0 dependencies (`rtl-sdr-rs`) are combinable with GPL-3.0-or-later per MPL-2.0 §3.3.

### Parity baseline

- Parity target: readsb commit `6a8287d7ad275fd3663918c74e6a7c2765b06a7e` (v3.16.20,
  2026-10-31). Every task targets this commit. Tracking later upstream changes is a separate,
  explicitly planned task, never folded into another one.
- The C reference is built by the flake (`readsb-reference` package) from that pinned commit
  and is the oracle for all differential tests.

### Compatibility bar

- The binary is named `oxide1090`, so it can be installed alongside C readsb. The `viewadsb`
  personality is selected, as in C, when `argv[0]` contains `viewadsb` (the shipped viewer
  name is `oxide1090-viewadsb`). Output is byte-identical to C when invoked under the same
  `argv[0]`; strings C hard-codes (`readsb version: ...`, `readsb starting up.`, `check readsb
  --usage ...`) are reproduced verbatim. `readsb`/`viewadsb` symlinks are a per-installer
  packaging option (Task 12).
- All command-line options (129 in a default build) are accepted with identical semantics,
  including GNU `getopt_long` unambiguous-prefix matching, per-option repeat behaviour,
  order-dependent device options, the `--devel=` and `--debug=` sub-grammars, and
  byte-identical `--help` / `--usage` / `--version` output.
- All wire protocols are byte-exact (Beast including readsb extensions `0xe3`, `0xe4`, `0xe8`,
  `0xeb`, `0xec`, `P`, `W`; SBS; raw/AVR; and later the rest).
- **JSON output is byte-exact**, not merely semantically equivalent: hand-written writers that
  reproduce readsb's printf formats and key order. This makes differential testing a plain
  byte comparison on deterministic replays.
- binCraft, heatmap, `rangeDirs.gz`: byte-exact (packed C structs with GCC bitfield layout).
- **Persistent state (`--write-state`) is bidirectionally compatible** with C readsb: oxide1090
  reads and writes the C `blob_XX.zstl` format, including the GCC layout of `struct aircraft`,
  `struct state`, `struct state_all`. Compressed bytes need not match; decompressed payloads do.
- Compressed outputs (gzip, zstd) are compared after decompression.

### Platform and architecture

- Linux only (x86_64 and aarch64). No macOS, no Windows.
- Threads plus epoll, mirroring readsb's thread model (reader, decode, upkeep, json, globeJson,
  globeBin, misc, apiUpdate, API workers). No async runtime.
- The event loop is built directly on `rustix` (`epoll`, `eventfd`), not `mio`, because the API
  workers need `EPOLLEXCLUSIVE`.
- Small, single-concern crates (prefix `oxide1090-`). Protocol codec crates do encode/decode
  only, no I/O. Release builds use `lto = "fat"`, `codegen-units = 1`, `panic = "abort"`.

### Dependencies

- Minimise external crates. Where only a small slice of a crate would be used, write an
  in-house stand-in crate instead (first instance: `oxide1090-conv` replacing `conv2`).
- In-house instead of external: numeric conversions, timezones, error types (hand-written `Display` /
  `Error`, no `thiserror`), logging (matching readsb's stderr format, no `tracing`), xtask
  argument parsing (no `clap`), number formatting.
- Accepted external crates: `rustix` (epoll, eventfd, termios, fs), `nusb` (USB, via
  `rtl-sdr-rs`), `rtl-sdr-rs` (used as-is, pinned, never auto-merged by Renovate), `flate2`
  with the pure-Rust `zlib-rs` backend (gzip), `zstd` (see below), a benchmark harness
  (dev-dependency only).
- **No linking against C libraries**, with exactly one approved exception: **libzstd**, via the
  `zstd` crate against the system library supplied by the flake through pkg-config. This
  exception is recorded in `agents.md` and `deny.toml` and is not precedent for others.
- SoapySDR and SDRplay require C/C++ vendor libraries and are therefore out of scope unless the
  maintainer explicitly opts in later.

### Output and logging

- stdout program output (help/usage, `--raw`, `--show-only`, stats display) is a byte-exact
  compatibility surface. stderr diagnostics are not: they keep readsb's wording for messages
  operators and tooling rely on, but add log levels.
- All output goes through the in-house `oxide1090-log` crate (no `println!`/`eprintln!`
  anywhere, xtask included): leveled diagnostics (journald `<N>` priority prefixes only when
  stderr is the journal), category-gated debug output mirroring readsb's `--debug` letters,
  level selected by the `OXIDE1090_LOG` environment variable (no new CLI flag), plus separate
  unleveled stdout and stderr channels.
- Log timestamps use local time with the zone abbreviation, as readsb does, via the in-house
  `oxide1090-tz` crate (TZif and POSIX TZ string parsing, honouring `TZ`).

### Lint policy

- freminal's clippy policy (pedantic, nursery, cargo, all groups at deny; `unwrap_used`,
  `expect_used`, cast lints denied) plus stricter additions, including workspace-wide denial
  of `as_conversions` and `indexing_slicing`.
- Every exception is an explicit, scoped `#[expect(lint, reason = "...")]`
  (`allow_attributes` is denied). Hot-path exceptions for raw indexing must be backed by a
  benchmark recorded in the task's completion notes.
- `unsafe_code` is forbidden workspace-wide. A crate that appears to need `unsafe` is a
  stop-and-ask.

### Test corpus

- Real captures (RTL-SDR IQ recordings and Beast dumps, supplied by the maintainer) live in a
  separate repository, `fredsystems/oxide1090-corpus`. It does not exist yet; it is created
  when the first task that needs it is activated (Task 03 or 04).

## Branch and Workflow Rules

- The task number **is** the execution order. Dependencies always point at lower numbers.
- Work happens on `task-NN/short-description` branches; `main` only receives merges.
- Status moves one way: `Stub` -> `Planned` -> `In progress` -> `Pending merge` -> `Complete`.
  **The PR merge is the `Complete` trigger.** The Task Summary and Completion Tracking tables
  are updated in the same commit.
- A task may merge only when every lower-numbered task is `Complete`.
- Only the next task to execute carries a per-subtask breakdown. Later tasks are enriched
  stubs, decomposed at activation against the code that exists then.

## Task Summary

| #   | Task                                 | Plan Document                      | Status        | Dependencies |
| --- | ------------------------------------ | ---------------------------------- | ------------- | ------------ |
| 01  | Foundation                           | `PLAN_01_FOUNDATION.md`            | Complete      | none         |
| 02  | Command-line parity                  | `PLAN_02_CLI.md`                   | Complete      | 01           |
| 03  | Decoding core                        | `PLAN_03_DECODE.md`                | Complete      | 01, 02       |
| 04  | Signal path (ifile)                  | `PLAN_04_SIGNAL.md`                | Stub          | 02, 03       |
| 05  | Event loop and stream protocols      | `PLAN_05_NET.md`                   | Stub          | 02, 03       |
| 06  | Tracking and aircraft database       | `PLAN_06_TRACK.md`                 | Stub          | 03, 05       |
| 07  | Tracking-dependent network outputs   | `PLAN_07_NET_OUTPUTS.md`           | Stub          | 05, 06       |
| 08  | File outputs                         | `PLAN_08_FILE_OUTPUTS.md`          | Stub          | 06           |
| 09  | Persistent state                     | `PLAN_09_STATE.md`                 | Stub          | 06, 08       |
| 10  | HTTP API                             | `PLAN_10_API.md`                   | Stub          | 06, 08       |
| 11  | Hardware: RTL-SDR and Beast serial   | `PLAN_11_HARDWARE.md`              | Stub          | 04, 05       |
| 12  | Packaging and side-by-side soak      | `PLAN_12_PACKAGING.md`             | Stub          | 01-11        |

## Dependency Details

- **02 and 03 touch disjoint crates** and run concurrently, merging 02 before 03. Task 03
  depends on Task 02 only for 02.1 (difftest `argv0`/environment/normalisers/harness
  locator) and 02.2 (the `readsb-harness` C oracle package): `task-03/decode` forks from
  `task-02/cli` at the 02.2 commit.
- **04 needs 02** because ifile replay is driven through the real CLI, and **03** for decoding.
- **05 needs 03** to decode network input. It covers only outputs that do not consult aircraft
  state (`beast_out`, `raw_out`), so it has no dependency on tracking.
- **06 needs 05** because its differential tests feed corpus Beast streams to both
  implementations over TCP, and emits `aircraft.json` as its oracle output.
- **07** (`beast_reduce`, all `sbs_out` variants, `json_out`, `vrs`, garbage port) reads
  aircraft state, so it needs 06.
- **09** reuses the binary layouts and globe/trace structures established in 08.
- **10** serves the same per-aircraft JSON and binCraft renderings produced in 08.

## Backlog (unnumbered, unordered)

Allocated a task number only when scheduled. Listing here implies no order.

- Protocols: ASTERIX in/out, Kinetic/BaseStation binary, UAT (`uat2esnt` port), Planefinder in,
  GPSD in, GNS HULC, Radarcape position, PROXY v1, `--dump-beast`.
- SDR backends (all pure Rust on `nusb`): HackRF (`hackrfone`), PlutoSDR (`plutosdr-rs`),
  BladeRF1 (`libbladerf-rs`), Airspy (`rs-spy`).
- Interactive (`--interactive`) terminal display and `viewadsb` interactive mode.
- Heatmap, ACAS logs, `replicate_state.sh` getState/replaceState protocol.
- Fuzzing infrastructure for all decoders and framers.
- Tracking upstream readsb changes past the parity baseline.

## Completion Tracking

| Task | Started    | Completed  | Notes                                                                                   |
| ---- | ---------- | ---------- | --------------------------------------------------------------------------------------- |
| 01   | 2026-10-31 | 2026-10-31 | 15 subtasks; merged locally into `main` (no remote yet, CI not yet run on GitHub)       |
| 02   | 2026-10-31 | 2026-11-01 | 02.1-02.14, cleanups 02.16-02.17; merged locally into `main`; networked CI passed later |
| 03   | 2026-10-31 | 2026-11-02 | 03.1-03.22; merged locally into `main`; CPR relative 1.03x C accepted (GAP-017)         |
