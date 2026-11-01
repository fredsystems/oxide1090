---
name: oxide1090-architecture
description: Use ONLY when working in the oxide1090 repository AND making a crate dependency change, thread-model change, or adding/moving a protocol codec crate. Defines the allowed crate layering (foundations -> decode -> signal/protocol codecs -> reactor/net/track -> outputs -> the oxide1090 binary), the readsb-mirroring thread model, the no-I/O rule for protocol codec crates, and the stop conditions for upward dependencies.
---

# oxide1090: crate layering and thread model

oxide1090 is built as small, single-concern crates (prefix `oxide1090-`), one
virtual-manifest workspace, feeding one binary (`oxide1090`, with the `viewadsb` personality dispatched
from `argv[0]`). This skill is the architecture contract between
tasks: it exists so that a crate added in one task never has to be
restructured by a later one because it reached upward.

This skill **grows per task**. Each task that lands a new crate adds it to
the layer tables below, in the same commit that adds the row to `agents.md`'s
workspace table. Treat a crate missing from both as not-yet-built, not as an
omission to guess at.

## What exists today

Sixteen workspace members exist. Everything in the layer tables below that is not
listed here is the **intended** shape from `Documents/MASTER_PLAN.md` and the
`PLAN_NN_*.md` stubs, not current code.

- `xtask` (Task 01.3) -- zero-dependency build/CI tool; logs via
  `oxide1090-log`.
- `oxide1090-conv` (Task 01.7) -- checked and explicit numeric conversions.
- `oxide1090-tz` (Task 01.8) -- pure-Rust TZif / POSIX `TZ` local time.
- `oxide1090-log` (Task 01.9) -- the only output path: leveled stderr
  diagnostics plus byte-exact stdout.
- `oxide1090-difftest` (Task 01.13, extended in Task 02.1) -- the C-versus-Rust
  differential test harness.
- `oxide1090-cparse` (Task 02.3) -- glibc-exact C-locale `strtol` / `strtoul` /
  `strtod` / `atoi` / `atof` and the C float-to-int casts.
- `oxide1090-cli` (Tasks 02.5-02.10) -- readsb's option tables, the `viewadsb`
  personality, byte-exact `--help` / `--usage`, the getopt engine, every option
  handler, and `configAfterParse`, producing a typed `Config`. It depends on
  `oxide1090-conv` and `oxide1090-cparse`.
- `oxide1090` (Task 02.11) -- the binary crate: `main` up to `configAfterParse`,
  `--snip`, and `--structs`. It depends on `oxide1090-cli` and `oxide1090-log`.
- `oxide1090-bits` (Task 03.2) -- Mode S bit-field extraction (a foundation).
- `oxide1090-crc`, `oxide1090-icao-filter`, `oxide1090-modeac`,
  `oxide1090-modes-message`, `oxide1090-commb`, `oxide1090-modes`,
  `oxide1090-cpr` (Tasks 03.3-03.10) -- the decode layer; see Decode below.

## The layers

Dependencies point only downward, never upward:

```text
the oxide1090 binary
        ^
outputs: oxide1090-bincraft, oxide1090-stats, oxide1090-globe,
         oxide1090-state, oxide1090-api
        ^
reactor / net / track: oxide1090-reactor, oxide1090-net,
                        oxide1090-track, oxide1090-db, oxide1090-json
        ^
signal / protocol codecs: oxide1090-convert, oxide1090-demod, oxide1090-sdr,
                           oxide1090-sdr-rtlsdr, oxide1090-sdr-beast,
                           oxide1090-proto-beast, oxide1090-proto-raw,
                           oxide1090-proto-sbs, oxide1090-cli
        ^
decode: oxide1090-crc, oxide1090-cpr, oxide1090-modeac, oxide1090-modes,
        oxide1090-modes-message, oxide1090-commb, oxide1090-icao-filter
        ^
foundations: oxide1090-conv, oxide1090-tz, oxide1090-log, oxide1090-cparse,
             oxide1090-bits, oxide1090-time, oxide1090-fmt
```

Tooling sits beside this graph, not inside it: `xtask` (build/CI) and
`oxide1090-difftest` (the C-versus-Rust differential test harness) may depend
on any first-party crate for their own purposes but no first-party production
crate may depend on them.

### Foundations

No dependency on any other first-party crate (aside from each other at the
same layer, where a later one needs an earlier one -- e.g. `oxide1090-time`
on `oxide1090-conv`). Single-purpose, no I/O beyond what the concern itself
requires (`oxide1090-tz` reads `/etc/localtime` and zoneinfo files, which is
its entire job):

- `oxide1090-conv` -- numeric conversions (Task 01.7). See
  `oxide1090-numeric-conversions`.
- `oxide1090-tz` -- TZif / POSIX-TZ local time (Task 01.8).
- `oxide1090-log` -- the workspace's only output path, leveled stderr
  diagnostics plus unleveled stdout (Task 01.9).
- `oxide1090-cparse` -- C-locale number parsing that matches glibc
  (`strtol`, `strtoul`, `strtod`, `atoi`, `atof`), plus the one home of the
  C float-to-int casts; depends on `oxide1090-conv` only (Task 02.3).
- `oxide1090-bits` -- Mode S bit-field extraction (`getbits` / `getbit`
  equivalents), fixed `[u8; N]` buffers, no allocation (Task 03.2, exists).
- `oxide1090-time` -- clock helpers the decode and signal paths need
  (Task 03/04, created when first needed).
- `oxide1090-fmt` -- byte-exact number and string formatting shared by the
  JSON and file-output layers (introduced minimally in Task 06, grown in
  Task 08).

### Decode (Task 03)

Depend on foundations and, within the layer, only along the DAG below. Pure
decode logic: given bytes in, typed message out. No sockets, no files, no
threads.

`oxide1090-crc` (Task 03.3, exists), `oxide1090-icao-filter` (Task 03.4, exists),
`oxide1090-modeac` (Task 03.5, exists), `oxide1090-modes-message` (Task 03.6,
exists), `oxide1090-commb` (Task 03.7, exists), `oxide1090-modes` (Tasks 03.8-03.9, exists),
`oxide1090-cpr` (Task 03.10, exists).

**Decode-layer dependency DAG.** The leaves `oxide1090-bits` (a foundation),
`oxide1090-crc`, `oxide1090-icao-filter`, `oxide1090-modeac`, and
`oxide1090-cpr` depend on foundations only. `oxide1090-modes-message` depends
on foundations. `oxide1090-commb` depends on `oxide1090-bits`,
`oxide1090-modes-message`, and `oxide1090-log`. `oxide1090-modes` depends on
all of them except `oxide1090-cpr`.

### Signal / protocol codecs (Tasks 02, 04, 05)

Depend on foundations and decode. This layer includes both the IQ-to-message
signal path and the wire protocol codecs, plus command-line parsing, because
all three are pure transform crates with no shared mutable state and no
sockets of their own:

- `oxide1090-convert`, `oxide1090-demod`, `oxide1090-sdr` (backend trait and
  magnitude-buffer ring; `ifile` lands in Task 04, `oxide1090-sdr-rtlsdr` and
  `oxide1090-sdr-beast` plug into the same trait in Task 11).
- `oxide1090-proto-beast`, `oxide1090-proto-raw`, `oxide1090-proto-sbs` --
  encode/decode only. **Protocol codec crates do no I/O.** `oxide1090-net`
  owns every socket, listener, client, writer, and connector; a codec crate
  that opens a socket or spawns a thread has crossed a layer boundary.
- `oxide1090-cli` -- the option tables, personalities, and `--help` /
  `--usage` rendering (Task 02.5, exists), then the hand-written option parser
  and typed `Config` (Task 02.6 onward). It depends on foundations only
  (`oxide1090-conv`, `oxide1090-log`, `oxide1090-cparse`); nothing above it
  may bypass it by re-parsing arguments.

### Reactor / net / track (Tasks 05, 06)

- `oxide1090-reactor` -- the epoll/eventfd event loop, built directly on
  `rustix` (no `mio`, because the API workers need `EPOLLEXCLUSIVE`).
- `oxide1090-net` -- sockets, services, clients, writers, connectors; uses
  the protocol codec crates above, never the reverse.
- `oxide1090-track` -- the aircraft table and tracking state machine.
- `oxide1090-db` -- the `aircraft.csv.gz` loader.
- `oxide1090-json` -- byte-exact JSON rendering, introduced in Task 06 with
  only what `aircraft.json` needs, grown in Task 08.

### Outputs (Tasks 07-10)

Depend on everything below. Reuse the protocol and json crates rather than
re-encoding: Task 07's `sbs_out` variants live in `oxide1090-proto-sbs`, its
`json_out` and VRS output reuse `oxide1090-json`.

- `oxide1090-bincraft`, `oxide1090-stats`, `oxide1090-globe` (Task 08).
- `oxide1090-state` (Task 09, bidirectionally compatible with the C
  `blob_XX.zstl` format).
- `oxide1090-api` (Task 10, hand-written HTTP/1.x server).

### The binary

The `oxide1090` binary crate (`crates/oxide1090`, Task 02.11) assembles every layer into the
`oxide1090` binary, dispatching `viewadsb` behaviour from `argv[0]` (through
`oxide1090-cli`'s `Personality`). It is the only crate allowed to depend on the full graph; no
library crate may depend on the binary crate. Today it wires only `oxide1090-cli` and
`oxide1090-log`: `main` returns an `ExitCode` after flushing the `oxide1090-log` channels, its
`LogConsole` is the production `oxide1090_cli::Console`, and where C would start the runtime it
logs `runtime not yet implemented; exiting` and exits 1. Each later task wires its layer in here.

## Thread model

Threads plus `epoll`, mirroring the C reference exactly -- no async runtime:
reader, decode, upkeep, json, globeJson, globeBin, misc, apiUpdate, and the
API worker pool. The decode thread owns the network epoll instance; the
optional `--decode-threads` pool and its three locks (decode, track, output)
are reproduced as in the C reference (Task 05). A thread named here that
does not exist yet is simply not implemented; do not invent a different
thread-per-task shape to fill the gap early.

## Hard rules

- **No upward dependencies.** A lower-layer crate may never depend on a
  higher one, even for a single type. If two crates in different layers both
  need a type, it belongs in the lower one, or in a foundations crate.
- **Protocol/codec crates do no I/O.** `oxide1090-proto-*`, `oxide1090-cpr`,
  `oxide1090-modes`, and their siblings take and return bytes/structs; they
  never open a file, a socket, or spawn a thread.
- **`unsafe_code` is forbidden workspace-wide**, enforced by
  `[workspace.lints.rust]`. A crate that appears to need `unsafe` is a
  stop-and-ask, not a judgment call.
- **No linking against C libraries**, with exactly one approved exception:
  libzstd, via the `zstd` crate against the system library the flake
  supplies through pkg-config (recorded in `deny.toml` and `agents.md`). This
  is not precedent for any other C library.

## When to stop and ask

- A new crate would need to depend on something in a layer above it. Stop --
  either the crate is misplaced or the boundary itself needs to move, and
  that is a maintainer decision, not an implementer one.
- A protocol codec crate wants to own a socket, a file handle, or a thread
  "just this once". Don't. Route it through `oxide1090-net` or the owning
  output crate.
- A crate appears to need `unsafe` to meet a performance target. Stop and
  surface the measurement; do not add `unsafe` and an `#[expect]` to route
  around the lint.
- A new crate would link a second C library. Stop; the libzstd exception is
  not a pattern to extend.
- This skill's layer tables disagree with what a task's `PLAN_NN_*.md` stub
  now says (the stub is decomposed closer to the code and may have moved a
  crate). Reconcile this skill in the same change that adds the crate; do
  not silently follow the stub while leaving this skill stale.
