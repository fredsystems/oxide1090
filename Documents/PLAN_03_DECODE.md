# PLAN_03_DECODE.md — Task 03: Decoding Core

## Status

`Complete` (2026-11-02). Branch `task-03/decode`, merged into local `main` by fast-forward.
Depends on: 01, 02 (02.1 and 02.2 only; see Execution Model).

## Goal

Port the Mode S / ADS-B decoding core so that, for every frame in the test corpus, the decoded
message is identical to the C reference, at equal or better throughput.

## Durable Decisions

- One crate per concern:
  - `oxide1090-bits` (bit-field extraction equivalent to `getbits`/`getbit`, fixed-size
    arrays, no allocation);
  - `oxide1090-crc` (CRC-24 and the syndrome error-correction tables);
  - `oxide1090-cpr`, `oxide1090-modeac`, `oxide1090-modes` (`decodeModesMessage` and the
    extended squitter decoders), `oxide1090-commb` (score-all BDS inference), and
    `oxide1090-icao-filter`;
  - plus `oxide1090-modes-message` (added at activation, below). `oxide1090-time` is not
    needed: decode reads no clock.
- The CRC error tables are ported algorithm-for-algorithm (`prepareSubtable`,
  `flagCollisions`, ordering) and verified by dumping both tables and comparing them.
- CPR is ported from `cpr.c`, including the reasonableness checks in relative decoding and
  the O(1) surface quadrant selection. `sdre-rust-adsb-parser`'s NL table and airborne global
  decode may be reused after verification; its surface algorithm may not.
- `sdre-rust-adsb-parser` is a reference and test-vector source only. No deku, no
  per-message allocation, and no tokio in the decode path.
- Hot paths get benchmarks compared against the C reference on identical input; regression
  threshold per `performance-benchmarks`.

## Activation Decisions (2026-10-31)

Resolved during activation from READ-ONLY audits of `mode_s.c`, `mode_s.h`, `crc.c`,
`cpr.c`, `cprtests.c`, `comm_b.c`, `mode_ac.c`, `icao_filter.c`, `fasthash.c`, `geomag.c`,
`ais_charset.c`, and `readsb.h` at the parity commit, with C experiments.

- **How the C side exposes decoded messages: C harness programs** in `harness/`, built by
  02.2's `readsb-harness` package. Adding a `.c` file adds a program; `flake.nix` does not
  change.
  - `decode_dump.c` calls the real `decodeModesMessage`/`scoreModesMessage` from
    `libreadsb.a` and prints **every** leaf field of `struct modesMessage`, with floats and
    doubles as `%a`. In the audit prototype, 50 runs were byte-identical. Its
    `displayModesMessage` mode matched the reference binary's stdout over Beast/TCP, except
    for wall-clock lines.
  - `crc_dump.c`, `cpr_sweep.c`, and `commb_dump.c` cover the leaf crates.
  - The reference binary's own `displayModesMessage` output is not used as the oracle: it
    prints tracking-derived values and low-precision floats and omits fields.
    `displayModesMessage` itself is ported with tracking (Task 06).
- **Decode is a pure function** of the frame bytes, the per-frame metadata (`remote`,
  `timestamp`), a small decode configuration, the CRC tables, and the ICAO filter (owned,
  mutable). It reads no aircraft table, receiver state, or clock. Its one stats side effect
  (`stats_current.cpr_filtered`) becomes a `DecodeStats` the caller passes in. Test inputs are
  therefore **ordered sequences** with explicit `icao`/`expire` directives, not flat frame
  lists.
- **Crate graph.** Within the decode layer, leaves depend on foundations only:
  - `bits`, `crc`, `icao-filter`, `modeac`, and `cpr` are the leaves;
  - `modes-message` depends on foundations;
  - `commb` depends on `bits`, `modes-message`, and `log`;
  - `modes` depends on all of them except `cpr`.
  The `oxide1090-architecture` skill records this DAG.
- **`oxide1090-modes-message` owns `ModesMessage`** and every enum it uses (address type,
  data source, altitude unit, heading type, CPR type, nav modes, SIL type, emergency, Comm-B
  format, decode result), plus the AIS charset. Both `modes` and `commb` write the message, so
  without this crate `commb` and `modes` would form a cycle.
- **CRC tables are built eagerly**, once, into an immutable `CrcTables`. They cost about
  7 µs for one-bit correction and about 0.17 s for `--aggressive` (two-bit), which C also
  pays at startup. Lazy building would add a branch to the hot diagnose path or stall the
  first message. The two-bit short table is built too, although it never changes behaviour,
  so the table comparison covers it.
- **The decode layer has its own `ErrorCorrection { Off, OneBit, TwoBit }`**, since decode
  cannot depend on `oxide1090-cli`. The binary maps `CrcFixMode` onto it when the decode path
  is wired (Task 04/05).
- **Floating point matches C type for type.** Every C `float` is `f32` and every `double` is
  `f64`, with identical operation order and narrowing points. Replacing Comm-B's float locals
  with double changes stored values; the audit measured this.
  - `sqrtf`/`sqrt` are IEEE-exact.
  - `atan2f`, `tan`, `pow`, and `exp` use Rust std's `f32::atan2`/`f64::tan`/`powf`/`exp`.
    On `*-linux-gnu`, these call the same glibc libm the reference links (same nixpkgs). This
    is std's existing libc linkage, not a new C library (confirmed by the maintainer at
    sign-off).
  - CPR uses only `floor`, `fmod`, and `fabs`, which are exact. Rust never contracts to FMA,
    and the reference is built `-std=c11` (no contraction).
- **ICAO filter hash.** The filter ports `addrHash` (from `aircraft.h`) privately for probe
  fidelity. The filter's observable semantics are exact membership plus the
  count-based resize thresholds. `fasthash64`/`fasthash32` are deferred to the task that
  needs `receiverId` (05/06).
- **Out of scope, with owners:**
  - `geomag.c` goes to Task 06 (tracking-only: magnetic-to-true heading);
  - `checkAcasRaValid` goes to Task 06 (it is called only from tracking and JSON);
  - `displayModesMessage` and the `*_to_string` tables go to Task 06/07;
  - `DF24` stays off (`ENABLE_DF24` is unset in the reference).
- **C indeterminate memory is not behaviour.** `callsign[9..15]` after a BDS 2,0 decode is
  uninitialised stack in C. The Rust port zero-fills it, and the harness dumps `callsign` up
  to its first NUL, capped at 8 characters. Short frames are zero-padded on both sides, as
  `netGetMM` does.
- **Corpus.** `fredsystems/oxide1090-corpus` is not created by this task. Inputs are:
  - a deterministic synthetic generator (03.11);
  - the 16 `sdre-rust-adsb-parser` raw frames and its Beast byte arrays, used as inputs only;
  - its three CPR pairs and NL boundary values, plus the `cprtests.c` vectors;
  - a maintainer-supplied Beast capture of at most 600 KB under
    `crates/oxide1090-modes/tests/fixtures/`, taken during busy traffic. It is not a blocker:
    if it has not arrived when 03.11 runs, 03.11 proceeds without it and a numbered
    follow-up subtask adds it before 03.14.
  The corpus repository is created with Task 04 (IQ recordings).
- **Benchmark harness:** `criterion` 0.8.2 (maintainer decision at sign-off; as freminal
  uses), a workspace dev-dependency only. C counterparts are `harness/bench_*.c` programs
  timing the same inputs, built with readsb's `-O2` CFLAGS.
- **Spike 01.14 float formatting** is not involved: decode formats nothing (the one
  `debug_callsign` stderr line is integer and character output).

## Execution Model

- Branch `task-03/decode`, in a worktree at `../oxide1090-task03`, forked from `task-02/cli`
  at the 02.2 commit. Task 02 continues concurrently in its own worktree, with one
  implementation sub-agent per worktree at a time.
- Subtasks run strictly in number order within Task 03. The orchestrator reviews each and
  commits it as `feat: 03.N -- ...` through the pre-commit hooks.
- **Files Task 03 never edits:** `flake.nix`, `flake.lock`, `.envrc`, `harness/Makefile`,
  `crates/oxide1090-difftest/**`, `crates/oxide1090-log/**`, `crates/oxide1090-conv/**`, and
  every Task 02 crate. Needing a change there is a stop, then re-sequencing.
- **New harness `.c` files:** before a subtask's verification can see a new file, the
  orchestrator runs `git add --intent-to-add` on it, because Nix flakes see only tracked files.
- **Merge:** Task 03 may merge only after Task 02 is `Complete`. Then:
  1. rebase `task-03/decode` onto `main`, resolving the expected mechanical conflicts in
     `Cargo.toml`, `Cargo.lock`, `agents.md`, the architecture skill, and `MASTER_PLAN.md`;
  2. run `cargo xtask ci`;
  3. do 03.15 (the COMPAT docs exist only after the rebase);
  4. do 03.16;
  5. `git merge --ff-only` on `main`.

## Subtasks

### 03.1 — Decode-side C harness programs

**Scope:** `harness/decode_dump.c`, `harness/crc_dump.c`, `harness/cpr_sweep.c`,
`harness/commb_dump.c`, `harness/README.md` (append program entries).

**What:** C programs, each defining its own `struct _Modes Modes` plus the stubs the archive
needs (`setExit`, `printACASInfoShort`), reading stdin and writing stdout.

- **`decode_dump`:** stdin is lines; `#` starts a comment.
  - Directives: `!nfix <0|1|2>` (first line only; then `crcInit` and `modesChecksumInit`),
    `!fixdf <0|1>`, `!decode_all <0|1>`, `!verbatim <0|1>`, `!ingest <0|1>`,
    `!garbage <0|1>`, `!remote <0|1>`, `!timestamp <u64>`, `!icao <hex>`
    (`icaoFilterAdd`), and `!expire` (`icaoFilterExpire`).
  - A frame line is `<hex>` of 2, 7, or 14 bytes. The harness zeroes a `struct modesMessage`,
    copies the bytes zero-padded to 14, sets `msgbits`, `remote`, and `timestamp`, and runs
    `scoreModesMessage` then `decodeModesMessage`.
  - It prints a block: `frame <hex>`, `score <n>`, `result <n>`, then every leaf field as
    `name=value` in `struct modesMessage` declaration order (floats and doubles `%a`,
    `callsign` as described above), then `cpr_filtered=<n>`, then a blank line.
  - A 2-byte line is a Mode A/C value, decoded with `decodeModeAMessage`.
- **`crc_dump`:** for `nfix` 1 and 2, prints the CRC byte table, the single-bit syndromes,
  and both error tables as `%06x errors bit0 bit1` lines (unused bit `-1`; `padding` never
  printed), each section headed. This is the audit's `dump_crc.c`, rewritten against
  `crc.h`'s API where possible. Where it is not, it unity-includes `crc.c`.
- **`cpr_sweep`:** lines `airborne <a> <b> <c> <d> <fflag>`, `surface <reflat> <reflon> ...`,
  `relative <reflat> <reflon> <cprlat> <cprlon> <fflag> <surface>`, with doubles in `%a`.
  For each it prints `rc lat lon` (`%a`).
- **`commb_dump`:** lines `<MB hex 7 bytes> <DR> <correctedbits> <baro_alt_valid> <baro_alt>
  <baro_alt_unit>`. For each it prints the format plus every field `decodeCommB` stores
  (`%a`), and the score of each BDS candidate.
- `harness/README.md`: one entry per program (I/O contract).

**Verification:**

- `nix build .#readsb-harness`;
- run each program on a small hand-written input and read the output;
- `decode_dump` on `8D4840D6202CC371C32CE0576098` prints `callsign` `KLM1023`;
- `crc_dump` section sizes are 51/107 entries (one-bit) and 1326/3831 (two-bit);
- `pre-commit run --all-files`.

**Prohibitions:** no Rust; no changes to `harness/Makefile` or existing harness files beyond
the README append; no readsb source patches.

**Stop:** report files and literal sample outputs.

### 03.2 — `oxide1090-bits`

**Scope:** `crates/oxide1090-bits/**`, root `Cargo.toml` (`members`,
`[workspace.dependencies]`), `Cargo.lock`, `agents.md` (row + paragraph), the architecture
skill (decode-layer DAG paragraph; `bits` under Foundations).

**What:**

- `pub fn getbit<const BIT: u32, const N: usize>(data: &[u8; N]) -> u8` and
  `pub fn getbits<const FIRST: u32, const LAST: u32, const N: usize>(data: &[u8; N]) -> u32`.
  Bit numbers are 1-based and MSB-first, as in mode_s.h:44-113. The C `assert`s become
  `const { assert!(...) }` checks that fail at compile time (`1 <= FIRST <= LAST`,
  `LAST - FIRST < 32`, `LAST <= 8 * N`).
- Runtime variants for computed positions: `getbit_at(data, bit) -> Result<u8, BitRangeError>`
  and `getbits_at(data, first, last) -> Result<u32, BitRangeError>`.
- `pub fn me_field(msg: &[u8; 14]) -> &[u8; 7]` and `mb_field` (the same bytes 4..11, via
  `split_first_chunk`/`first_chunk`), plus `modes_message_len_by_type(df: u32) -> u32`.
- No indexing (use `get`, chunk APIs, and `u8 -> usize` lookups on fixed arrays).
- Tests: exhaustive `getbits` over every (first, last) pair for random frames, against a
  naive bit-loop reference implementation in the test; compile-fail is documented, not tested.

**Verification:** `direnv exec <worktree> cargo xtask ci`.

**Prohibitions:** no decode logic; no external crates.

**Stop:** report files, test count, and verification output.

### 03.3 — `oxide1090-crc`

**Scope:** `crates/oxide1090-crc/**`, root `Cargo.toml`, `Cargo.lock`, `agents.md`, the
architecture skill (decode layer list).

**What:**

- Port crc.c:
  - `pub fn modes_checksum(msg: &[u8; 14], bits: MessageBits) -> u32`, with
    `enum MessageBits { Short = 56, Long = 112 }` (crc.c:67-82);
  - `pub struct ErrorInfo { pub syndrome: u32, pub errors: u8, pub bit: [i8; 2] }` and
    `pub static NO_ERRORS: ErrorInfo`;
  - `pub struct CrcTables` with `CrcTables::new(ErrorCorrection)`, built eagerly with
    `prepareSubtable`, the sort, the duplicate drop, and `flagCollisions` ported
    algorithm-for-algorithm, including iteration order;
  - `CrcTables::diagnose(&self, syndrome, bits) -> Option<&ErrorInfo>` (binary search over
    unique sorted syndromes; `NO_ERRORS` for 0; `None` for `Off`);
  - `pub fn fix_bit_errors(msg: &mut [u8; 14], info: &ErrorInfo)`.
- `pub enum ErrorCorrection { Off, OneBit, TwoBit }`.
- The byte table is a `const` computed by a `const fn`.
- Tests:
  - known checksums;
  - every single-bit error on random valid frames is diagnosed and fixed;
  - a differential test (`tests/c_tables.rs`) renders both modes in `crc_dump`'s exact format
    and byte-compares against `crc_dump`, skipping when `OXIDE1090_READSB_HARNESS` is unset.

**Verification:** `direnv exec <worktree> cargo xtask ci`.

**Prohibitions:** no decode policy (DF-specific acceptance is 03.8); no lazy building.

**Stop:** report files, test count, table build times (`OneBit`, `TwoBit`), and verification
output.

### 03.4 — `oxide1090-icao-filter`

**Scope:** `crates/oxide1090-icao-filter/**`, root `Cargo.toml`, `Cargo.lock`, `agents.md`,
the architecture skill.

**What:**

- Port icao_filter.c:
  - two open-addressed, linear-probe `u32` tables (`a` and `b`), each `2^bits` buckets, with
    bits in 8..=20;
  - the empty marker `0xFFFF_FFFF`;
  - `add` writes the active table and grows one bit when `occupied > buckets / 3`, copying
    only the active table;
  - `test` checks `a`, then `b`;
  - `expire` shrinks one bit when `occupied < buckets / 9`, then clears the inactive table and
    swaps.
- `addrHash` (aircraft.h:6-29) is ported as a private function.
- API: `IcaoFilter::new()`, `add(u32)`, `test(u32) -> Membership` (`enum Membership
  { Present, Absent }`), and `expire()`.
- Tests: grow and shrink thresholds; the 60-120 s two-generation lifetime expressed in
  `expire` calls; membership across a resize (an inactive-generation entry is dropped);
  `0xFFFFFFFF`-adjacent addresses. The differential coverage is via `decode_dump` sequences
  in 03.11.

**Verification:** `direnv exec <worktree> cargo xtask ci`.

**Prohibitions:** no clock; no locking (single-threaded owner).

**Stop:** report files, test count, and verification output.

### 03.5 — `oxide1090-modeac`

**Scope:** `crates/oxide1090-modeac/**`, root `Cargo.toml`, `Cargo.lock`, `agents.md`, the
architecture skill.

**What:**

- Port mode_ac.c and the Mode A helpers from track.h:
  - `internal_mode_a_to_mode_c`;
  - `mode_a_to_mode_c(u32) -> Option<i32>` (table lookup through `mode_a_to_index`);
  - `mode_c_to_mode_a(i32) -> u32`;
  - `mode_a_to_index`, `index_to_mode_a`, and `squawk_hex_to_dec`.
- The 4096-entry tables are `const`, built by `const fn` at compile time.
- Tests:
  - exhaustive `internal_mode_a_to_mode_c` over all 4096 codes against the audit dump
    (`modeac_dump.txt`), committed as `tests/fixtures/modeac_tables.txt`;
  - 1280 valid entries;
  - modeC range -12..=1267.

**Verification:** `direnv exec <worktree> cargo xtask ci`.

**Prohibitions:** no `decodeModeAMessage` (that is 03.9, in `modes`).

**Stop:** report files, test count, and verification output.

### 03.6 — `oxide1090-modes-message`

**Scope:** `crates/oxide1090-modes-message/**`, root `Cargo.toml`, `Cargo.lock`, `agents.md`,
the architecture skill.

**What:**

- `pub struct ModesMessage` with every field of `struct modesMessage`
  (readsb.h:1001-1258), named as the C field in snake_case, with C-exact types: `float` ->
  `f32`, `double` -> `f64`, sized integers as sized, 0/1 validity flags as `bool`, enums
  below.
  - Nested C structs become nested Rust structs (`nav`, `opstatus` with its bitfields as plain
    fields, `accuracy`).
  - `msg: [u8; 14]`, `callsign: [u8; 16]`, and the other arrays at their C sizes.
- `ModesMessage::default()` equals C's zeroed struct (`netGetMM` is a plain `memset`;
  `ADDR_UNKNOWN` is assigned by `decodeModesMessage` itself, after the all-zero-frame early
  return).
- Enums with explicit C discriminants (`#[repr(u8)]` or `i32` as in C), each with
  `as_c(&self)` returning the C integer value for dumps:
  - `AddrType`, `DataSource` (order matters: compared by order), `AltitudeUnit`,
    `HeadingType`, `CprType`, `NavAltitudeSource`, `SilType`, `Emergency`, `CommBFormat`,
    `AirGround`;
  - `DecodeResult` (the `decode_return` codes);
  - `NavModes(u8)`, a bitmask newtype with the C constants.
- `pub const AIS_CHARSET: &[u8; 64]` (ais_charset.c).
- Tests: discriminants equal the C values (asserted against literals transcribed with
  readsb.h line references); the default matches the zeroed-struct expectations.

**Verification:** `direnv exec <worktree> cargo xtask ci`.

**Prohibitions:** no decode logic; no display or `*_to_string` tables.

**Stop:** report files, test count, and verification output.

### 03.7 — `oxide1090-commb`

**Scope:** `crates/oxide1090-commb/**`, root `Cargo.toml`, `Cargo.lock`, `agents.md`, the
architecture skill.

**What:**

- Port comm_b.c except `checkAcasRaValid`, as
  `pub fn decode_comm_b(mm: &mut ModesMessage) -> CommBFormat`:
  - the early return on `DR != 0` or `correctedbits > 0`;
  - nine scored decoders in C order (Empty, BDS10, 20, 30, 17, 40, 50, 60, 44) run with
    `store = false`;
  - the best score wins, a top tie is `Ambiguous`, and the winner is re-run with
    `store = true`.
- Float types, libm calls, and operation order exactly as in C (see Activation Decisions).
- The `debug_callsign` rejected-character line goes through
  `oxide1090_log::debug_cat!(Category::Callsign, ...)`, with the C wording.
- Tests:
  - unit vectors per BDS;
  - a differential test (`tests/c_commb.rs`) feeding 200,000 deterministic random MB payloads,
    plus structured payloads per BDS (with DR, corrected bits, and DF20 altitude variants),
    through `commb_dump`, comparing format, stored fields (bit-exact), and per-candidate
    scores.

**Verification:** `direnv exec <worktree> cargo xtask ci`.

**Prohibitions:** no tracking state; no `checkAcasRaValid`; no `f64` where C has `float`.

**Stop:** report files, test count, and verification output.

### 03.8 — `oxide1090-modes`: frame-level decode and scoring

**Scope:** `crates/oxide1090-modes/**` (new: `src/lib.rs`, `src/config.rs`,
`src/decoder.rs`, `src/score.rs`, `src/fields.rs`, `src/df.rs`), root `Cargo.toml`,
`Cargo.lock`, `agents.md`, the architecture skill.

**What:**

- `pub struct DecodeConfig` with fields:
  - `fix_df: FixDf { Enabled, Disabled }`;
  - `decode_all: DecodeAll { Enabled, Disabled }`;
  - `net_verbatim: NetVerbatim { Enabled, Disabled }`;
  - `net_ingest: NetIngest { Enabled, Disabled }`;
  - `garbage_ports: GarbagePorts { Configured, Unset }`.
- `pub struct DecodeStats { pub cpr_filtered: u64 }`.
- `pub struct Decoder { crc: CrcTables, icao: IcaoFilter, config: DecodeConfig }`, with:
  - `Decoder::new(ErrorCorrection, DecodeConfig)`;
  - `icao_filter_mut()`;
  - `score(&self, msg: &[u8; 14], validbits: u32) -> i32` (mode_s.c:309-419, including
    `correct_aa_field`, with the code's scores, not the comment's);
  - `decode(&mut self, mm: &mut ModesMessage, stats: &mut DecodeStats) -> DecodeResult`
    (mode_s.c:443-803), with every DF path (0, 4, 5, 11, 16, 17, 18, 19, 20, 21, 24-31):
    - CRC handling per DF (DF11 IID rules, DF17/18 fix-and-filter rules, the
      address-unchanged acceptance at mode_s.c:560);
    - `fixDF17msgtype`;
    - the `decode_return` / `decode_all` control flow;
    - the ICAO filter add (mode_s.c:778);
    - the garbage/MLAT policy;
    - `decodeID13Field`/`decodeAC13Field`/`decodeAC12Field` in `fields.rs`;
    - the DF20/21 `decode_comm_b` call.
- DF17/18 dispatch calls a placeholder `decode_extended_squitter` that only extracts the type
  code and subtype, until 03.9.
- Tests: unit tests per DF path. No differential test yet (03.11 covers it), but run
  `decode_dump` on the DF0/4/5/11/16/20/21 sample frames from the audit and compare in a
  smoke test.

**Verification:** `direnv exec <worktree> cargo xtask ci`.

**Prohibitions:** no ES sub-decoders; no display; no tracking fields set.

**Stop:** report files, test count, and verification output.

### 03.9 — `oxide1090-modes`: extended squitter and Mode A decoders

**Scope:** `crates/oxide1090-modes/src/es/**` (new: one file per ES message family),
`src/df.rs`, `src/mode_a.rs`, `crates/oxide1090-modes/tests/es.rs`.

**What:**

- Port `decodeExtendedSquitter` (mode_s.c:1454-1556), including DF18 CF handling and
  `setIMF`, and every sub-decoder:
  - `decodeESIdentAndCategory` (TC 1-4);
  - `decodeESSurfacePosition` (5-8);
  - `decodeESAirbornePosition` (0, 9-18, 20-22, with the `cpr_filtered` stat);
  - `decodeESAirborneVelocity` (19, subtypes 1-4, with the exact `sqrtf`/`atan2f` narrowing);
  - `decodeESTestMessage` (23);
  - `decodeESAircraftStatus` (28);
  - `decodeESTargetStatus` (29, v1 and v2);
  - `decodeESOperationalStatus` (31, versions 0-2);
  - `decodeMovementFieldV0`/`V2`.
- Also `decodeModeAMessage` as `pub fn decode_mode_a_message(mm: &mut ModesMessage,
  mode_a: u32)`.
- Add `Decoder::config_mut(&mut self) -> &mut DecodeConfig` (03.8 review decision): the
  03.11 interpreter applies `decode_dump`'s mid-sequence config directives without losing
  ICAO filter state. Remove 03.8's temporary `#[expect(dead_code)]` on `decode_ac12_field`.
- Tests:
  - the 10 non-surface `sdre-rust-adsb-parser` DF17 frames with asserted values, after
    confirming each expected value against `decode_dump` output;
  - unit vectors per type code.

**Verification:** `direnv exec <worktree> cargo xtask ci`.

**Prohibitions:** no CPR position decoding (`modes` stores raw CPR fields only); no tracking.

**Stop:** report files, test count, and verification output.

### 03.10 — `oxide1090-cpr`

**Scope:** `crates/oxide1090-cpr/**`, root `Cargo.toml`, `Cargo.lock`, `agents.md`, the
architecture skill.

**What:**

- Port cpr.c:
  - `pub fn decode_cpr_airborne(even_lat, even_lon, odd_lat, odd_lon, latest: CprParity)
    -> Result<(f64, f64), CprError>`;
  - `decode_cpr_surface(reflat, reflon, even_lat, even_lon, odd_lat, odd_lon, latest)`;
  - `decode_cpr_relative(reflat, reflon, cpr_lat, cpr_lon, parity: CprParity, kind:
    CprKind)`;
  - `enum CprParity { Even, Odd }`, `enum CprKind { Airborne, Surface }`, and
    `enum CprError { Retry, BadData }` (C -1 / -2).
- `cprNLFunction` as a 58-threshold table with strict `<` (NaN -> 1), chosen as
  `partition_point` vs the branch ladder on the 03.14 benchmark; the first implementation is
  the ladder, ported literally.
- `cprModInt`, `cprModDouble`, `cprNFunction`, and `cprDlonFunction` stay private.
- Tests:
  - every `cprtests.c` vector (55 vectors, 80 checks) ported 1:1;
  - the three `sdre` airborne pairs;
  - NL boundaries (each threshold and its neighbours);
  - `Retry`/`BadData` vectors;
  - a bit-exact differential sweep (`tests/c_sweep.rs`): 1,000,000 deterministic inputs
    across all three functions through `cpr_sweep`, comparing rc and result bits.

**Verification:** `direnv exec <worktree> cargo xtask ci`.

**Prohibitions:** no reference-position selection or range checks (those are tracking, Task
06); no tolerance in the sweep.

**Stop:** report files, test count, and verification output.

### 03.11 — Decode differential test suite

**Scope:** `crates/oxide1090-modes/tests/c_decode.rs`, `crates/oxide1090-modes/tests/support/**`
(generator, dump renderer, `decode_dump` input writer, test-only Beast reader),
`crates/oxide1090-modes/tests/fixtures/**`, `crates/oxide1090-modes/Cargo.toml`
(dev-dependency `oxide1090-difftest`).

**What:**

- `support/c_dump.rs`: `render_block(frame, score, result, &ModesMessage, &DecodeStats)` in
  `decode_dump`'s exact format. This is test code only.
- `support/interp.rs` runs the same directive language in process against `Decoder`.
- `support/gen.rs`: a deterministic generator (in-test xorshift, fixed seeds) producing
  sequences that:
  - establish addresses (DF11 IID 0 / clean DF17);
  - emit every DF with valid CRC, and every ES type code and subtype with structured
    payloads;
  - emit Comm-B payloads shaped per BDS;
  - add one-bit and two-bit errors (address-changing and not);
  - include DF bit errors (for `fixdf`), all-zero frames, 7-byte frames carrying DF17, and
    Mode A/C values;
  - interleave `!expire` ticks.
- Matrix: `nfix` 0/1/2 x `decode_all` 0/1 x `fixdf` 0/1 x `remote` 0/1, with `verbatim`,
  `ingest`, and `garbage` varied in dedicated sequences.
- Inputs also include:
  - the 16 `sdre` raw frames;
  - frames extracted from the `sdre` Beast byte arrays;
  - the maintainer's Beast capture, if supplied (`fixtures/capture.beast`, at most 600 KB).
- Each sequence runs through `decode_dump` and through the in-process interpreter, and the
  outputs are byte-compared. The test reports the count of frames compared.
- A dense `atan2f` sample: velocity frames covering a 64x64 stride grid of (ew, ns) over the
  reachable range, plus the axes and the supersonic range.

**Verification:** `direnv exec <worktree> cargo xtask ci`; report frames compared (target at
least 1,000,000 across the matrix) and test runtime.

**Prohibitions:** no normalisation beyond the documented `callsign` cap; no tolerance; no
skipping mismatches (a mismatch is fixed in the owning crate's subtask scope or becomes a
numbered cleanup subtask).

**Stop:** report files, counts, mismatches (must be 0), and verification output.

### 03.12 — Benchmark harness and C bench programs

**Scope:** root `Cargo.toml` (`[workspace.dependencies]` bench harness entry), `Cargo.lock`,
`deny.toml` (only if the licence or multiple-versions check requires it), `harness/bench.h`
(shared timing helpers, header-only), `harness/bench_bits.c`,
`harness/bench_crc.c`, `harness/bench_icao.c`, `harness/bench_modeac.c`,
`harness/bench_decode.c`, `harness/bench_commb.c`, `harness/bench_cpr.c`, `harness/README.md`.

**What:**

- Add `criterion = "0.8.2"` to `[workspace.dependencies]` (default features), used only as a
  dev-dependency.
- Each C bench reads the same binary input file the Rust bench uses (a frame list, a syndrome
  list, an address list, or a CPR input list). Each takes `<input-file> <iterations>`, times
  the loop with `clock_gettime(CLOCK_MONOTONIC)` after one warm-up pass, and prints
  `<name> <ns-per-op>` per measured function.
- Inputs are generated by a Rust test-support function (03.13) and written to `target/`, not
  committed.

**Verification:** `nix build .#readsb-harness`; `cargo xtask deny`; `cargo xtask ci`.

**Prohibitions:** no Rust benches yet; no bench harness features beyond the defaults needed.

**Stop:** report files and verification output.

### 03.13 — Rust benches: bits, crc, icao-filter, modeac

**Scope:** `crates/oxide1090-{bits,crc,icao-filter,modeac}/benches/*.rs`, those crates'
`Cargo.toml` (`[[bench]] harness = false`, dev-dependency),
`.opencode/skills/oxide1090-bench-table/SKILL.md` (catalogue rows; fix the stale
"no crate beyond xtask" text).

**What:**

- Benches with fixed, documented IDs:
  - `getbits` (const and `_at`);
  - `modes_checksum` 56/112;
  - `diagnose` hit/miss, at `OneBit` and `TwoBit`;
  - `IcaoFilter::test`, `add`, `expire`;
  - `mode_a_to_mode_c`.
- Each bench also writes its input file for the matching C bench (via a shared
  `bench_inputs` helper per crate).
- Capture the Rust and C numbers on identical input (same host, quiet shell, three runs each,
  median) and record them in this document's completion notes in the `performance-benchmarks`
  table format, with a C column.
- Any `indexing_slicing` exception considered necessary is a stop, with the numbers.

**Verification:** `cargo xtask ci`; `cargo bench -p <crate>` for each.

**Prohibitions:** no `as`/indexing workarounds to win a benchmark; no code changes outside
`benches/` (a slower-than-C result is a stop, not a fix-in-place).

**Stop:** report the benchmark table (Rust vs C) and verification output.

### 03.14 — Rust benches: decode, commb, cpr

**Scope:** `crates/oxide1090-{modes,commb,cpr}/benches/*.rs`, those crates' `Cargo.toml`, the
bench-table skill.

**What:**

- Benches:
  - `Decoder::decode` over a realistic mix (the 03.11 generator's default mix, and the Beast
    fixture if present);
  - `Decoder::score`;
  - `decode_comm_b` (mix, including BDS 6,0 with DF20 altitude);
  - the three CPR decodes;
  - the NL ladder vs `partition_point` (choose the faster; if `partition_point`, that change
    is a follow-up subtask, not done here).
- Same capture and recording procedure as 03.13.

**Verification:** as 03.13.

**Prohibitions:** as 03.13.

**Stop:** report the benchmark table and verification output.

### 03.15 — COMPAT documents: decoding coverage (after rebase onto Task 02)

**Scope:** `Documents/COMPAT_COVERAGE.md`, `Documents/COMPAT_GAPS.md`.

**What:** per the `oxide1090-wire-compat-docs` checklist:

- add a **Decoding** section to coverage: one row per DF and per ES type code / Comm-B BDS,
  plus CRC correction modes, Mode A/C, and CPR functions, each `Verified` with the
  differential test named;
- add gap entries for out-of-scope pieces with owners (`displayModesMessage`, `geomag`,
  `checkAcasRaValid`, DF24 build option) and the zero-filled `callsign` tail.

**Verification:** `pre-commit run --all-files`.

**Prohibitions:** no other markdown files; no option, protocol, or output row edits beyond
decoding.

**Stop:** report.

### 03.17 — Cleanup: per-architecture C float-to-int casts in CPR (after rebase)

Surfaced in 03.10 review. `cpr.c` casts `floor(...)` results to `int`, which C leaves
undefined for NaN and out-of-range values (reachable with NaN or infinite reference
positions). `oxide1090-cpr` hard-codes the x86_64 result (`i32::MIN`, as `cvttsd2si`
gives). That contradicts PLAN_02's decision to reproduce each architecture's behaviour:
aarch64 saturates, and NaN gives 0. The shared helper `oxide1090-cparse::c_double_to_i32_trunc`
lives on Task 02's branch and is only reachable after the rebase.

**Scope:** `crates/oxide1090-cpr/**`, `Cargo.lock`.

**What:** replace the private truncating helper with
`oxide1090_cparse::c_double_to_i32_trunc` (new dependency on the foundation crate
`oxide1090-cparse`, allowed by the layer rules). Keep the x86_64 test pin and add an
aarch64 cfg-gated expectation.

**Verification:** `cargo xtask ci`; `tests/c_sweep.rs` still at 0 mismatches.

**Scheduling:** after Task 02 merges and `task-03/decode` is rebased onto `main`, before
03.15.

### 03.18 — Performance: `getbit_at` / `getbits_at` runtime range check

Surfaced by 03.13's capture (baseline below). `getbit_at` is 28% slower than C (0.705 vs
0.552 ns/op). The likely cause is `buffer_covers`, a `const fn` loop whose trip count
depends on the runtime bit, so it does not fold into one comparison.

**Scope:** `crates/oxide1090-bits/src/extract.rs`.

**What:** give the runtime path a single-comparison bound check: precompute the bit length
of `N` once, in a const, and compare against it, with no loop. Keep the compile-time checks
of the const-generic forms unchanged. No `as`, no indexing, no `unsafe`, no lint exception.

**Verification:** `cargo xtask ci`. Re-run `getbits` against `bench_bits` (same procedure as
03.13): `getbit_at` and `getbits_at` at or below C, and no other `getbits` ID regressing more
than 5% against its 03.13 number.

**Stop:** if C cannot be matched without a lint exception, report the numbers.

### 03.19 — Performance: `IcaoFilter::add` growth

Surfaced by 03.13's capture. `icao_add` (adding 1,000 addresses to a fresh filter, growth
included) is 18% slower than C (6.677 vs 5.639 ns/op). The likely causes are a fresh
allocation of both tables per resize, re-adding through the full `add` path, and the
per-call table-full check.

**Scope:** `crates/oxide1090-icao-filter/src/filter.rs`.

**What:** make resize reinsert through a probe-only path, without re-running the growth and
full checks per element, and reuse allocations where C's semantics allow. Table contents and
probe order must stay identical to C; the model test and the decode differential are the
proof. No `unsafe`, no lint exception.

**Verification:** `cargo xtask ci` (including the randomised model test and
`tests/c_decode.rs`). Re-run `icao_filter` against `bench_icao`: `icao_add` at or below C,
and the other ICAO IDs not regressing more than 5%. Also re-measure `diagnose_one_bit_hit`,
which was 6% slower with overlapping ranges, and record whether it is noise.

**Stop:** as 03.18.

### 03.20 — Performance: `CrcTables::diagnose` one-bit hit path

Surfaced by 03.13 and confirmed in 03.19. `diagnose_one_bit_hit` is 6-11% slower than C
(Rust 3.505 / 3.531 ns/op against C 3.188-3.310; Rust is stable, C's spread is wider). The
miss path is faster than C. The table is small (107 long-frame entries at one-bit
correction), and C uses `bsearch` with a comparator.

**Scope:** `crates/oxide1090-crc/src/tables.rs` (and only the private lookup structure it
owns).

**What:** measure first: `binary_search_by_key` codegen against a branch-light lower-bound
loop over the sorted syndromes, a separate contiguous `Vec<u32>` of syndromes searched apart
from the `ErrorInfo` entries (cache density), or both. Pick the fastest that keeps
`diagnose`'s contract identical (`NO_ERRORS` for 0, `None` when absent or `Off`). No
`unsafe`, no indexing exception.

**Verification:** `cargo xtask ci` (including `tests/c_tables.rs` and `tests/c_decode.rs`);
the crc bench against `bench_crc` with the 03.13 method: `diagnose_one_bit_hit` at or below
C, and no other crc ID regressing more than 5%.

**Stop:** if C cannot be matched within those rules, report the numbers to the maintainer.

### 03.21 — Cleanup: the 03.11 generator builds DF16 frames it means as DF17

Surfaced in 03.14 (while writing the decode bench input). In
`crates/oxide1090-modes/tests/support/generator.rs`, `es_structured` and `establish` build
"DF17" frames with first byte `0x80 | capability`, which is DF16 (DF17 is `0x88 | ca`).
The frames still compare identically against C, so no mismatch was hidden, but the
structured extended-squitter path through those two builders never reaches DF17 decoding.
Only `extended_squitter` produces real DF17s. Introduced in 03.9/03.11 (`d7333a9`,
`3819052`).

**Scope:** `crates/oxide1090-modes/tests/support/generator.rs` (and coverage asserts in
`tests/support/coverage.rs` if they need a new floor).

**What:** use `0x88 | ca` for DF17 (and `0x90 | cf` for DF18 where the same pattern exists).
Add a coverage assert that structured ES frames reach `msgtype == 17` in the expected
proportion.

**Verification:** `cargo xtask ci`; `tests/c_decode.rs` still 0 mismatches, with the frame
count reported.

**Scheduling:** before 03.15.

### 03.22 — Performance: inline exact floor for CPR on the baseline x86-64 target

Surfaced by 03.14. On the baseline x86-64 target (no SSE4.1 `roundsd`), Rust's
`f64::floor` / `trunc` compile to calls into in-binary software routines, and CPR's
`floor`-then-integer path also calls `trunc` on an already-floored value. GCC inlines these.
Measured: airborne 1.12x, surface 1.19x, relative 1.50x C; with `-C target-cpu=native`
all three are below C. Raising the deployment baseline is a maintainer decision and is not
taken here.

**Scope:** `crates/oxide1090-conv/**` (one new function family in the sanctioned float
module), `crates/oxide1090-cpr/src/**`.

**What:**

- Add to `oxide1090-conv`, exact for every `f64`:
  - `floor_f64(x) -> f64`: for `|x| < 2^52`, truncate through the sanctioned `as` cast and
    subtract 1 when the result exceeds `x`, preserving `-0.0` and C's sign behaviour.
    Otherwise return `x` (already integral, or NaN/inf).
  - The `floor`-to-`i32` conversion CPR needs, through the same path.
- Exhaustive and randomised tests against `f64::floor`, bit-for-bit, including `-0.0`,
  `±0.5`, subnormals, `±2^52` boundaries, NaN and infinities.
- Use them in `oxide1090-cpr` in place of `floor` + `c_trunc`. Combine with 03.17's
  per-architecture handling of out-of-range values, so 03.17 runs first.
- No `unsafe`, and no `as` outside the sanctioned module.

**Verification:** `cargo xtask ci` (`tests/c_sweep.rs`, 1,000,000 cases, 0 mismatches);
the cpr bench against `bench_cpr` with the 03.13 method: all three IDs at or below C.

**Stop:** if C cannot be matched, report the numbers and the target-baseline option to the
maintainer.

### 03.16 — Completion bookkeeping

**Scope:** this document, `Documents/MASTER_PLAN.md`.

**What:** Completion Notes (per subtask: commit hash, decisions, deviations, test counts,
benchmark tables vs C). Then `Pending merge`, then `Complete` as the last commit on the
branch, followed by `git merge --ff-only` on `main`.

**Verification:** `pre-commit run --all-files`; the two tables agree.

**Stop:** report.

## C Reference Sources

`mode_s.c`, `mode_s.h`, `crc.c`, `crc.h`, `cpr.c`, `cpr.h`, `cprtests.c`, `comm_b.c`,
`comm_b.h`, `mode_ac.c`, `icao_filter.c`, `icao_filter.h`, `ais_charset.c`, `aircraft.h`
(`addrHash`), `track.h` (Mode A helpers), `readsb.h` (`struct modesMessage`). Not needed:
`geomag.c` (Task 06), `fasthash.c` (Task 05/06).

## Completion Notes

Environment note: this machine has no network, so `cargo xtask ci`'s `deny` step cannot fetch
the advisory database; each subtask runs the full sequence with `cargo deny --locked
--offline check` in its place. A networked `cargo xtask ci` run is owed before the merge.

### 03.1

- `decode_dump` mirrors the Beast network input path (`decodeBinMessage` in `net_io.c`:
  `netGetMM` zeroed message, zero-padded `msg`, `remote`, `timestamp`, `msgbits`) and
  `modesInit`'s init order (`modesChecksumInit`, `icaoFilterInit`, `modeACInit`, the
  `show_only` seed). It prints 188 leaf fields per frame (pointer members omitted), verified
  in declaration order by script; `_Static_assert(sizeof(struct modesMessage) == 600)`.
- `score <n>` is `scoreModesMessage`'s return (run on a copy, since scoring may flip a bit);
  the `score=` field is `mm->score`, which only the demodulator sets.
- Deviation from the plan's wording: `msgbits` is preset before decode, so an all-zero frame
  (which returns before decode assigns it) keeps the preset value. The Rust interpreter in
  03.11 performs the identical setup, so the comparison is unaffected.
- `crc_dump` unity-includes `crc.c`; its tables reproduce the audit dump byte-for-byte
  (one-bit 51/107, two-bit 1326/3831 entries). `commb_dump` unity-includes `comm_b.c` to
  print each candidate's score.
- `ND` (a `struct modesMessage` field) added to `.dictionary.txt` for codespell.

### 03.2

- `getbit`/`getbits` take the bit range as const generics with inline `const { assert!() }`
  checks (invalid ranges fail to compile, verified by hand for each rule); `getbit_at` /
  `getbits_at` validate at runtime into `BitRangeError`. `me_field`/`mb_field` are infallible
  `const fn`s via array patterns.
- Unlike C's 1-5-byte branches, `getbits` always assembles a zero-extended five-byte window
  and shifts/masks, with no per-width branch; throughput vs C is measured in 03.13.
- `#[inline]` rather than `#[inline(always)]` (clippy's `inline_always`, no exception added).
- Fix commit `b7603f8`: 03.1 left `typos` red on the `ND` field name (pre-commit runs
  codespell, not typos); `ND` added to `typos.toml`.
- Tests: 256 workspace tests; `getbits_at` checked exhaustively over every valid range for
  200 random frames against a bit-loop reference.

### 03.3

- `oxide1090-crc`: `modes_checksum`, `CRC_TABLE` (const fn), `single_bit_syndromes`,
  `ErrorInfo` / `NO_ERRORS` (all-zero, as C's static), `ErrorCorrection`, and `CrcTables`
  (`new`, `diagnose`, `short_table`, `long_table`), plus `fix_bit_errors`.
- Port notes:
  - the depth-first build order and qsort-then-drop-every-duplicate match C;
  - C's `errors = -1` collision marker is a parallel flag vector, because `errors` is `u8`;
  - `fix_bit_errors` skips an out-of-range position instead of writing out of bounds.
- One scoped `#[expect(clippy::indexing_slicing)]`, on the `const fn` that computes
  `CRC_TABLE` at compile time: iterators are unavailable in const fns, and an out-of-bounds
  index there is a compile error. It is not a runtime path, so it needs no benchmark.
- `tests/c_tables.rs`: both correction modes rendered in `crc_dump`'s format are
  byte-identical to the C dump (about 6,061 lines).
- Table build (release): `OneBit` 5.3 µs; `TwoBit` 55.5 ms (C: about 165 ms).
- Tests: 279 workspace tests.

### 03.4

- `oxide1090-icao-filter`: `IcaoFilter::{new, add, test, expire}` and
  `Membership::{Present, Absent}`, with C's two-generation open-addressed tables, probe
  sequence, `addrHash`, and grow/shrink thresholds reproduced. `addr_hash` is checked
  against C known-answer vectors.
- C oddities reproduced and documented:
  - `test(0xFFFF_FFFF)` is always `Present`, because the empty marker equals the address;
  - `add(0xFFFF_FFFF)` stores nothing but bumps `occupied`, until a resize recounts;
  - an `expire` shrink keeps the active generation and drops the older one.
- C's "ICAO hash table full" and size-change messages go through `oxide1090-log` (`error!`,
  `warn!`) with C's wording. The crate therefore depends on `oxide1090-log` as well as
  `oxide1090-conv`.
- `agents.md`'s crate table was re-padded for the wider row (MD060).
- Tests: 25 crate tests, including a randomised run against a two-generation model;
  workspace 304.

### 03.5

- `oxide1090-modeac`:
  - `INVALID_ALTITUDE`, and the `const` tables `MODE_A_TO_C_TABLE` / `MODE_C_TO_A_TABLE`,
    built by `const fn`. C's collision `assert` becomes a compile-time check.
  - `internal_mode_a_to_mode_c`, `mode_a_to_mode_c`, `mode_c_to_mode_a`, `mode_a_to_index`,
    `index_to_mode_a`, `squawk_hex_to_dec`, plus `squawk_dec_to_hex` (track.h, same helper
    family; added beyond the plan's list).
- Deviation: `mode_a_to_mode_c` returns `INVALID_ALTITUDE` in-band, as C does (the plan said
  `Option<i32>`), so call sites port one-to-one.
- `mode_c_to_mode_a`'s C `modeC += 13` overflow (UB) uses `wrapping_add`, which matches the
  compiled C; listed for the COMPAT_GAPS undefined-behaviour section (03.15).
- Tests: both tables compared entry by entry with the C dump fixture
  (`tests/fixtures/modeac_tables.txt`); 1280 valid entries, range -12..=1267. 330 workspace
  tests.

### 03.6

- `oxide1090-modes-message`:
  - `ModesMessage` (188 leaves in C order, matching `decode_dump`'s list one-for-one; the
    pointer members `client`, `aircraft`, `messageBuffer` are omitted);
  - nested `GroundSpeed`, `Accuracy`, `OpStatus`, `Nav`;
  - C-valued enums `DataSource`, `AddrType`, `AltitudeUnit`, `AirGround`, `SilType`,
    `CprType`, `HeadingType`, `CommBFormat`, `Emergency`, `NavAltitudeSource`, `TrackAngle`,
    `DecodeResult`, each with `as_c()`, generated by one private macro;
  - `NavModes(u8)`, `AIS_CHARSET`.
- Plan correction: the default is the fully zeroed struct (`addrtype` = `AdsbIcao` = 0).
  `netGetMM` is a plain `memset`, and `decodeModesMessage` assigns `ADDR_UNKNOWN` after the
  all-zero-frame early return. The 03a audit was wrong on this; the plan text is fixed.
- `int8_t` members stay `i8`: several hold -1/0/+1 or counts, so they are not 0/1 flags.
  C `bool` and one-bit bitfields are `bool`, with four scoped
  `#[expect(clippy::struct_excessive_bools)]` (the wire-message layout boundary).
- `nd` (the snake_case `ND` field) allowed in `typos.toml`.
- Tests: discriminants pinned to `readsb.h` lines; every leaf read at its C-exact type and
  its name checked against `harness/decode_dump.c`; workspace 354.

### 03.7

- `oxide1090-commb`: `decode_comm_b` (DR/correctedbits gate, nine scored candidates in C
  order, a top tie is `Ambiguous`, the winner re-run with `Store::Yes`) and
  `candidate_scores`. There is one module per register. The rejected-callsign line goes
  through `debug_cat!(Category::Callsign, ...)` with C's wording.
- `oxide1090-modes-message` gained the off-by-default `c-dump` feature:
  `c_dump::render_fields` (`decode_dump`'s field block) and a glibc-exact `%a` formatter,
  enabled only through dev-dependencies. 03.11 reuses it.
- Float fidelity: C's mixed precision is reproduced (for example `track_rate -= 16` in f32,
  `roll -= 90.0` in f64 then narrowed). Three scoped `#[expect(clippy::suboptimal_flops)]`,
  because `mul_add` would change results. Else-arms that C's early validity gate makes
  unreachable are omitted and commented.
- Differential (`tests/c_commb.rs`): 260,000 cases (200,000 random, 60,000 structured, every
  format reached), 0 mismatches. An f32-for-f64 change produced 1,480 mismatches before it
  was reverted.
- Tests: workspace 435.

### 03.8

- `oxide1090-modes`:
  - `DecodeConfig` with its five two-variant enums, and `DecodeStats`;
  - `Decoder::{new, icao_filter_mut, config, score, decode}`, with `new` seeding the
    filter with `BADDR`, as `modesInit` does with the default `show_only`;
  - `fields.rs` (`decode_id13_field`, `decode_ac13_field`, `decode_ac12_field`,
    `set_squawk_from_id13`);
  - every DF path, `fixDF17msgtype`, `decode_return` as a `ControlFlow` helper, the ICAO add,
    the garbage/MLAT policy, and the DF20/21 `decode_comm_b` call.
- `Modes.*` read by decode: `fixDF`, `decode_all`, `net_verbatim`, `netIngest`,
  `garbage_ports` (in `DecodeConfig`), `nfix_crc` (`ErrorCorrection`), and `debug_callsign`
  (inside Comm-B, through `oxide1090-log`). Nothing else.
- `score` takes `&[u8; 14]`: C flips the caller's byte 0 while probing DF17 but restores it
  on every path. Scores follow the code, not the comment.
- The ES placeholder sets only `metype`. `mesub` is set by the sub-decoders in C, and DF18
  CF handling is 03.9.
- Notes for Task 05 wiring:
  - C seeds the filter with the `--show-only` value. `Decoder::new` always seeds `BADDR`,
    which never matches a 24-bit address, so only occupancy timing differs. The seed becomes
    a parameter when the decoder is wired.
  - The config is otherwise fixed at construction; `config_mut` arrives in 03.9 (review
    decision).
- One temporary `#[expect(dead_code)]` (`decode_ac12_field`, first used by 03.9).
- Smoke differential (`tests/df_smoke.rs`): 13 scenarios, 5,028 non-ES frames, 0
  mismatches. Eight deliberate mutations were each caught (the DF18 hex-range garbage rule
  is reachable only in unit tests until 03.9). Tests: 77 unit tests; workspace 513.

### 03.9

- Ported `decodeExtendedSquitter` with DF18 CF handling and `setIMF`, every ES sub-decoder
  (`src/es/**`, one module per message family), the movement-field decoders, and
  `decode_mode_a_message`. Added `Decoder::config_mut`, and the `cpr_filtered` stat is
  written where C increments it. 03.8's temporary `dead_code` expect is removed.
- Float fidelity: `sqrtf` of the double sum narrowed to float, `atan2f(..) * 180.0f /
  (float)M_PI` in f32 (`std::f32::consts::PI` asserted bit-identical to `(float)M_PI`), and
  double-to-float narrowing points as in C. There are five scoped `#[expect]` attributes:
  `suboptimal_flops` / `manual_midpoint` on C's literal expressions, and one
  `too_many_arguments` on a test helper.
- sdre-rust-adsb-parser disagrees with C in places, and C wins (noted in `tests/es.rs`):
  - sdre reads the vertical-rate source bit backwards;
  - sdre computes speed and heading without C's `+0.5` and f32 rounding;
  - sdre trims the callsign;
  - sdre reports TCAS engaged where C leaves the mode bits alone;
  - C treats surface movement 1 as a valid 0 ground speed.
  All 14 sdre frames are covered (the plan said 10).
- Smoke differential: 385,562 frames, 0 mismatches. It covers every type code and subtype, a
  velocity grid at step 7 including supersonic, all 65,536 Mode A/C codes, mid-stream config
  changes, and DF18 control fields. A `sqrtf` narrowing mutation was caught.
- `es/convert.rs` duplicates `oxide1090-commb`'s private narrowing helpers. A shared home
  would be `oxide1090-conv`, which Task 03 may not edit; this is left for a later task.
  `tests/df_smoke.rs` (about 2,170 lines) is folded into `tests/support/` by 03.11, whose
  scope already covers it.
- Two stale "arrives in 03.9" doc lines were fixed during review.
- Tests: workspace 624.

### 03.10

- `oxide1090-cpr`: `decode_cpr_airborne`, `decode_cpr_surface`, and `decode_cpr_relative`
  returning `Result<(f64, f64), CprError>` (C writes its out-parameters only on success),
  with `CprParity`, `CprKind`, and `CprError::{Retry, BadData}` (`as_c()`).
- The public fields are `u32`, as in `ModesMessage`, and are reinterpreted bit-for-bit as
  C's `int`, so out-of-range fields behave as in C.
- Audit correction: surface `BadData` does fire, with fields wider than 17 bits.
- `cprNLFunction` is ported as C's literal ladder. Rust's f64 `%` is `fmod`, checked.
  There are four scoped `#[expect(clippy::suboptimal_flops)]`.
- C's `(int) floor(...)` on NaN or out-of-range values is hard-coded to the x86_64 result;
  cleanup 03.17 makes it per-architecture after the rebase.
- Tests:
  - all 55 `cprtests.c` vectors (80 checks), with C's tolerance and also bit-exact;
  - the three sdre pairs, bit-exact;
  - all 58 NL thresholds with their neighbours;
  - `tests/c_sweep.rs`: 1,000,000 inputs through `cpr_sweep`, 0 mismatches. Mutations were
    caught apart from one equivalent mutant; a missed threshold `<=` is covered by the
    exact-threshold unit test.
  - Workspace: 651 tests.

### 03.11

- `tests/c_decode.rs` plus `tests/support/`:
  - an interpreter of `decode_dump`'s directive language;
  - a block renderer and a deterministic generator;
  - sweeps and coverage asserts;
  - a streaming runner that compares block by block, so memory stays flat;
  - a test-only Beast extractor and the sdre inputs.
- `tests/df_smoke.rs` is merged in and deleted, with the same seeds.
- Results: 1,612,201 frames in 188 sequences, 0 mismatches, about 21 s (16 workers).
  - The matrix is `nfix` 0/1/2 x `decode_all` x `fixdf` x `remote`, set at the head and
    changed mid-stream, plus `verbatim` / `ingest` / `garbage` sequences.
  - Field sweeps, the step-7 velocity grid, and all 65,536 Mode A/C codes are included.
  - sdre: the 17 raw frames (one more than the plan's 16), all of their 1-bit errors, their
    2-bit errors under `nfix` 2, and the 5 Beast streams.
- A deliberately broken `!fixdf` produced 1,613 mismatches before it was reverted.
- `fixtures/capture.beast` is absent. The test prints a note and the code path awaits the
  maintainer's capture, which is a follow-up before 03.14.
- Review fixes:
  - stale `df_smoke.rs` references in `tests/es.rs` and `agents.md` (whose `oxide1090-modes`
    paragraph was also out of date) were corrected;
  - a `concat!` split that hid a hex frame from `typos` was undone, and upper-case hex
    frames are ignored through `typos.toml` instead.
- The implementer briefly staged a deletion with `git rm --cached`, which was forbidden, and
  undid it; nothing else was affected.
- Tests: workspace 674.

### Rebase onto Task 02 (2026-11-01)

- `task-03/decode` was rebased onto `main` after Task 02 merged (`962bbf2`). Conflicts were
  mechanical and resolved by script, per commit:
  - `Cargo.toml` (union of `members` and `[workspace.dependencies]`);
  - `Cargo.lock` (regenerated offline);
  - `.dictionary.txt` and `agents.md` (union);
  - `MASTER_PLAN.md` (main's tables, with Task 03 `In progress` and its tracking row).
- The union duplicated `agents.md`'s crate table, because Task 03 had re-padded it. Several
  rebased commits therefore carry a markdownlint-invalid table. The reconciliation commit
  rebuilds one aligned table. It also brings the architecture skill's "What exists today" and
  Decode text up to date: sixteen members, `oxide1090-cli`'s real dependencies, and the
  in-layer DAG.
- After the rebase the combined suite is 1,127 tests, all passing.

### 03.12

- `criterion = "0.8.2"` added to `[workspace.dependencies]`. It resolves offline from the
  local cache (74 packages); no crate uses it yet.
- `harness/bench.h` plus seven C bench programs (`bench_bits`, `bench_crc`, `bench_icao`,
  `bench_modeac`, `bench_decode`, `bench_commb`, `bench_cpr`), built with readsb's `-O2`
  CFLAGS. The shared contract is `<program> <input-file> <iterations>`, printing
  `<id> <ns-per-op>`, with little-endian inputs (magic plus count plus fixed records). Record
  formats and bench IDs are in `harness/README.md`, which 03.13 and 03.14 mirror.
- Departures:
  - the widest `getbits` readsb uses is `(25, 56)`, so the plan's "(33, 88)-style" field
    became `getbits_25_56`;
  - `icao_expire` times `icaoFilterExpire` after untimed refills, subtracted with
    `bench_exclude_begin` / `bench_exclude_end`;
  - message setup is part of the timed op for decode and Comm-B (the Rust benches do the same);
  - inputs are validated up front, because readsb's asserts are live.

### 03.13

- Criterion benches with the C bench IDs. Each bench writes its deterministic input to
  `target/bench-inputs/` in the C format, so both sides run identical records:
  `crates/oxide1090-bits/benches/getbits.rs`, `oxide1090-crc/benches/crc.rs`,
  `oxide1090-icao-filter/benches/icao_filter.rs`, `oxide1090-modeac/benches/modeac.rs`.
  The bench-table skill catalogue has rows for all four.
- Method: pinned to one core (`taskset -c 4`, Ryzen 9 9950X), three back-to-back rounds,
  median. Rust ns/op is criterion's median pass time divided by the records; C's is its
  printed ns/op.

| Bench ID | Rust (ns/op) | C (ns/op) | Rust/C |
| --- | --- | --- | --- |
| `getbits_9_32` | 0.260 | 0.298 | 0.873 |
| `getbits_25_56` | 0.184 | 0.191 | 0.962 |
| `getbit_33` | 0.142 | 0.210 | 0.674 |
| `getbits_at` | 1.825 | 5.168 | 0.353 |
| `getbit_at` | 0.705 | 0.552 | 1.277 |
| `modes_checksum_56` | 1.517 | 2.845 | 0.533 |
| `modes_checksum_112` | 6.301 | 9.508 | 0.663 |
| `diagnose_one_bit_hit` | 3.505 | 3.310 | 1.059 |
| `diagnose_one_bit_miss` | 3.451 | 3.628 | 0.951 |
| `diagnose_two_bit_hit` | 7.046 | 20.038 | 0.352 |
| `diagnose_two_bit_miss` | 7.005 | 21.135 | 0.331 |
| `icao_test_hit` | 1.947 | 2.436 | 0.799 |
| `icao_test_miss` | 2.110 | 2.478 | 0.852 |
| `icao_add` | 6.677 | 5.639 | 1.184 |
| `icao_expire` | 47.854 | 52.703 | 0.908 |
| `mode_a_to_mode_c` | 0.592 | 0.789 | 0.750 |

- Three IDs are slower than C: `getbit_at`, `icao_add`, and `diagnose_one_bit_hit` (the
  last overlapping C's range). They are scheduled as performance subtasks 03.18 and 03.19;
  library code was not changed in 03.13.

### 03.18

- The runtime range check of `getbit_at`/`getbits_at` is now one comparison against
  `const { bit_length(N) }` (`checked_mul`, no loop). The compile-time asserts are unchanged.

| Bench ID | 03.13 Rust | New Rust | C (re-run) | New Rust/C |
| --- | --- | --- | --- | --- |
| `getbits_9_32` | 0.260 | 0.254 | 0.289 | 0.880 |
| `getbits_25_56` | 0.184 | 0.180 | 0.185 | 0.971 |
| `getbit_33` | 0.142 | 0.136 | 0.202 | 0.675 |
| `getbits_at` | 1.825 | 1.472 | 5.045 | 0.292 |
| `getbit_at` | 0.705 | 0.520 | 0.538 | 0.967 |

### 03.19

- `IcaoFilter::add` probes and writes in one pass (a private `insert` returning `Stored` /
  `Present` / `Full`). `resize` reinserts the old active table through a probe-only `place`,
  with no per-element growth or full checks; that is safe because the old entries are
  distinct and below the new threshold. Table contents were hash-checked as identical before
  and after; probe order is unchanged.

| Bench ID | 03.13 Rust | New Rust | C (re-run) | New Rust/C |
| --- | --- | --- | --- | --- |
| `icao_test_hit` | 1.947 | 3.012 | 2.363 | 1.274 |
| `icao_test_miss` | 2.110 | 2.079 | 2.419 | 0.859 |
| `icao_add` | 6.677 | 5.472 | 5.541 | 0.988 |
| `icao_expire` | 47.854 | 46.734 | 50.130 | 0.932 |

- The `icao_test_hit` change is code placement in the bench binary, not a regression:
  - `test`, `holds` and `probe` are untouched, and the compiled hot loop is
    instruction-for-instruction identical; the loop moved by 0x20 bytes across a cache-line
    boundary.
  - Restoring the original `filter.rs` and adding one print to the bench file reproduced the
    same 1.84 -> 2.90 jump.
  - Accepted as measurement artefact on this evidence; the decode-level bench (03.14) is the
    meaningful check.
- `diagnose_one_bit_hit` reproduced as 6-11% slower than C, which is real; it is scheduled
  as 03.20.

### 03.20

- `CrcTables::diagnose` now looks syndromes up in a private `SyndromeIndex`
  (`src/syndrome_index.rs`). It is an open-addressed Fibonacci-hash index from syndrome to
  position in the sorted table, with at least 2x slots and linear probing. The sorted tables
  (`short_table()` / `long_table()`) and `diagnose`'s contract are unchanged. It costs up to
  64 KiB extra at `TwoBit`.
- Deviation: the plan's candidate list (binary search variants, a separate syndrome Vec) was
  measured and could not reach C without `unsafe`. LLVM turns the safe branch-light loops back
  into branches, and branchy forms win only by memorising the replayed bench and then regress
  the two-bit table 3x. The hash index was accepted at review.
- Tests: every entry is found at its position; a binary search agrees on every nearby
  syndrome; the empty index finds nothing; `tests/c_tables.rs` and `tests/c_decode.rs` pass.

| Bench ID | 03.13 Rust | New Rust | C (re-run) | New Rust/C |
| --- | --- | --- | --- | --- |
| `modes_checksum_56` | 1.517 | 1.495 | 2.788 | 0.54 |
| `modes_checksum_112` | 6.301 | 6.306 | 9.338 | 0.68 |
| `diagnose_one_bit_hit` | 3.505 | 0.592 | 3.207 | 0.18 |
| `diagnose_one_bit_miss` | 3.451 | 0.588 | 3.568 | 0.16 |
| `diagnose_two_bit_hit` | 7.046 | 0.663 | 18.607 | 0.04 |
| `diagnose_two_bit_miss` | 7.005 | 0.831 | 18.953 | 0.04 |

- The numbers held across a full rebuild and after the module move. Tests: workspace 1,132.

### 03.14

- Criterion benches with the C bench IDs: `crates/oxide1090-modes/benches/decode.rs`,
  `oxide1090-commb/benches/commb.rs` (with a shared `benches/support/` generator),
  `oxide1090-cpr/benches/cpr.rs`.
  - The decode input mix was checked with `decode_dump`: 80% accepted, 57% DF17, 5% DF18,
    about 9% each of DF11, DF4/5 and DF20/21, and about one frame in seven damaged.
  - Rows added to the bench-table skill.
- Method as 03.13, plus an independent repeat and a rebuild-and-rerun.

| Bench ID | Rust (ns/op) | C (ns/op) | Rust/C |
| --- | --- | --- | --- |
| `score_modes_message` | 11.377 | 13.639 | 0.834 |
| `decode_modes_message` | 24.844 | 25.692 | 0.967 |
| `decode_comm_b` | 19.3 | 22.663 | 0.85 |
| `decode_cpr_airborne` | 17.272 | 15.398 | 1.122 |
| `decode_cpr_surface` | 22.614 | 19.003 | 1.190 |
| `decode_cpr_relative` | 30.194 | 19.839 | 1.522 |

- `decode_comm_b`'s first rounds swung 19.2-22.7. Five further pinned runs gave 19.3; host
  noise.
- CPR is slower because of the software `floor`/`trunc` calls on the baseline x86-64 target
  (a `-C target-cpu=native` build is below C on all three); scheduled as 03.22.
- NL lookup: the literal ladder is faster than `partition_point` on the shipped baseline
  build (1.92 against 2.25 ns per latitude on record latitudes), so no follow-up. The order
  flips with `target-cpu=native`.
- Found a pre-existing generator bug (DF16 frames meant as DF17), recorded as cleanup 03.21.

### 03.17

- `oxide1090-cpr` now uses `oxide1090_cparse::c_double_to_i32_trunc` (a new dependency);
  the private x86_64-only `c_trunc` is gone. `oxide1090-conv` moved to dev-dependencies (used
  only by the sweep test and the bench).
- The x86_64 pins are unchanged. The aarch64 expectations for NaN/infinite references were
  derived by hand from cparse's documented behaviour and are not yet run (no aarch64 host),
  so they are owed with the first aarch64 CI run. The 1,000,000-case sweep stays at 0
  mismatches.

### 03.22

- `oxide1090-conv` gains `floor_f64` and `floor_f64_to_i32`, which are bit-for-bit
  `f64::floor` and C's `(int) floor(x)` without a libm call or `as`: round through `±2^52`,
  correct, `copysign` for the sign of zero. It also gains `integral_f64_to_i32`. All are
  tested against `floor` on 10,000,000 random bit patterns plus edge sets.
- Deviation: the plan's truncate-through-`as` design was measured slower (saturation
  fix-ups), so the `2^52` rounding form was used.
- `oxide1090-cpr`:
  - every `floor` and `(int) floor` goes through these, with `c_double_to_i32_trunc` (03.17)
    on the error path for the per-architecture results;
  - a crate-private exact `fmod` (`src/fmod.rs`) computes an integer remainder of the
    mantissas scaled by a power of two, and falls back to `%` outside its safe range;
  - the `fmod` is bit-for-bit against `%` on 5,000,000 pairs plus edge sets.
- A Dekker-product `fmod` was implemented and found exact but slower, because CPR's divisors
  have full 53-bit mantissas.
- `tests/c_sweep.rs`: 0 mismatches. Tests: workspace 1,150.

| Bench ID | 03.14 Rust | New Rust | C (same set) | New Rust/C |
| --- | --- | --- | --- | --- |
| `decode_cpr_airborne` | 17.272 | 14.831 | 15.714 | 0.944 |
| `decode_cpr_surface` | 22.614 | 18.948 | 19.150 | 0.990 |
| `decode_cpr_relative` | 30.194 | 20.819 | 20.274 | 1.027 |

- The host was loaded (load average 4-9); a second set gave 0.953 / 1.001 / 1.047.
  `decode_cpr_relative` stays 3-5% above C, raised with the maintainer (options: accept,
  trim the NL call path, or raise the x86-64 baseline to v2/SSE4.1).

### 03.21

- `es_structured` and `establish` now build DF17 as `0x88 | ca`. All first bytes go through
  `first_byte(df, low3)`; the audit found no other wrong DF. Seeds and frame totals are
  unchanged.
- What C decodes them as changed: DF16 192,228 -> 17,511 (now only the intended
  `long_address_parity` frames), DF17 468,028 -> 643,397.
- New coverage floors (DF17 at least 400,000, DF18 at least 100,000, DF16 at least 5,000,
  and DF17 above 20x DF16) would have caught the bug.
- `tests/c_decode.rs`: 1,612,201 frames, 0 mismatches. Tests: workspace 1,152.
- The implementer ran `git stash` / `git stash pop` against instructions while measuring the
  pre-fix counts; the stash list is empty and only the two in-scope files changed.

### 03.15

- `COMPAT_COVERAGE.md` gains a Decoding section (65 rows in seven tables: DFs, frame-level
  decode including CRC modes and the ICAO filter, ES type codes and DF18 CFs, Comm-B
  registers, Mode A/C, CPR, and decode-adjacent pieces not ported). 60 rows are `Verified`
  with test names and counts; the Mode C-to-A table is `Implemented` (no decode path reaches
  it, and its evidence is the C table dump); four rows are `Not started` with owners.
- `COMPAT_GAPS.md`:
  - GAP-010: zero-filled callsign tail. C copies all 16 bytes into `struct aircraft`, so it
    also matters for Tasks 06 and 09.
  - GAP-011: `displayModesMessage` not ported.
  - GAP-012: `checkAcasRaValid` not ported.
  - GAP-013: DF24 build option. C still decodes DF24-31; only scoring and the demodulator
    exclude them.
  - GAP-014: the ICAO filter seed is `BADDR`. With `--show-only X`, C accepts frames from X
    at once. Owner 05.
  - GAP-015: aarch64 CPR expectations not yet run.
  - GAP-016: `geomag`.
  - Three UB rows: `mode_ac.c:91`, and `cpr.c:345` / `cpr.c:362` (relative decode). The
    global CPR casts cannot leave the `int` range, so they are not UB rows.

### Maintainer decisions and close-out (2026-11-02)

- The `decode_cpr_relative` gap (1.03-1.05x C) is accepted and recorded as GAP-017.
- The maintainer's Beast capture (`crates/oxide1090-modes/tests/fixtures/capture.beast`,
  at most 600 KB) arrives later; the `c_decode` code path for it already exists. It is
  carried as an open follow-up, to be added with Task 04's corpus work or as a small
  standalone change.
- A networked `cargo xtask ci` ran green on the branch tip (2026-11-02): advisories ok, bans
  ok, licences ok, sources ok, and 1,152 tests. The earlier "no network" runs were a
  temporary loss of network access, not caused by `direnv`.

### Workspace state at the end of Task 03

- New crates: `oxide1090-bits`, `oxide1090-crc`, `oxide1090-icao-filter`, `oxide1090-modeac`,
  `oxide1090-modes-message`, `oxide1090-commb`, `oxide1090-modes`, `oxide1090-cpr`.
  New harness programs: `decode_dump`, `crc_dump`, `cpr_sweep`, `commb_dump`, and seven
  `bench_*`.
- 1,152 tests (nextest) plus doc tests.
- Differential evidence, all with 0 mismatches: 1,612,201 decoded frames; 260,000 Comm-B
  cases; 1,000,000 CPR inputs; byte-identical CRC tables; both Mode A/C tables.
- Against C on identical input: full decode 0.95x, scoring 0.84x, Comm-B 0.85x, CRC and
  bits faster. CPR airborne 0.94x and surface 0.99x; relative 1.03x (GAP-017).
- Owed: the first aarch64 run (the CPR and cast expectations).

### Follow-up: live Beast capture (2026-11-02)

- The maintainer's capture (600,000 bytes; 30,751 frames from a live readsb Beast output,
  including readsb's all-zero Mode A/C heartbeats) is committed as
  `crates/oxide1090-modes/tests/fixtures/capture.beast` and marked binary in
  `.gitattributes`.
- `tests/c_decode.rs` replays it under six configurations (`nfix` 0/1/2, `decode_all`,
  `fixdf` off, `remote`, and `verbatim` / `ingest` / `garbage`): 184,506 frames, 0
  mismatches. The suite is now 194 sequences and 1,796,707 frames.
- `COMPAT_COVERAGE.md` counts and `agents.md` were updated to match.
