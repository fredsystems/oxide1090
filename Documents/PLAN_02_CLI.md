# PLAN_02_CLI.md — Task 02: Command-Line Parity

## Status

`Complete` (2026-11-01). Branch `task-02/cli`, merged into local `main` by fast-forward. Depends
on: 01.

## Goal

Accept every command-line option of the C reference with identical semantics and produce
byte-identical `--help`, `--usage`, and `--version` output (when invoked under the same
`argv[0]`), for both the `readsb` and `viewadsb` personalities. The binary is named
`oxide1090`. Establish the compatibility coverage and gap documents.

## Durable Decisions

- Hand-written parser in its own crate (`oxide1090-cli`); no `clap`. It reproduces readsb's own
  `argp.c` shim (not glibc argp) on top of glibc `getopt_long(argc, argv, "", ...)`:
  - unambiguous long-option prefixes are accepted; ambiguous ones are errors;
  - `--opt=value` and `--opt value` both work;
  - `--help`, `--usage`, `--version`, `-V`, `-?` are recognised only as `argv[1]`, and exit
    with status 1 when extra arguments follow (the output is still printed in full);
  - positional arguments are errors;
  - a getopt-level error prints four stderr lines (glibc diagnostic, `Try ...` line,
    `Error parsing ...`, `invoked by: ...`) and exits 1; a positional prints only the last two.
- Per-option repeat behaviour is reproduced exactly: overwrite (most), append
  (`--net-connector`), accumulate (`--debug`, `--devel`), reset (`--filter-DF`), conditional
  (`--stats` only when the interval is still unset).
- Order-dependent options are reproduced: Beast/ifile options before `--device-type` are
  errors, with the reference's message.
- The option table is data (one source of truth) from which the parser, `--help`, and
  `--usage` are generated. `--help` is not wrapped; `--usage` wraps (see 02.5).
- `viewadsb` personality selected by `argv[0]` containing `viewadsb` anywhere (C `strstr` on
  the full `argv[0]`, case-sensitive), with its 16-option table, pre-seeded
  `127.0.0.1,30005,beast_in` connector, and different help prologue.
- Undocumented behaviours included: `--structs` (prints oxide1090's own struct sizes; exact
  output is not a compatibility surface), `--snip`, every `--devel=` keyword (unknown keywords
  silently ignored), `--db-file=tar1090` / `none` / empty-string handling, the `--uuid-file`
  raw 48-byte read, `--receiver-focus` dash stripping, `--json-trace-interval` side effects
  on trace chunk sizing.
- Only the default-build option table (129 rows, 128 distinct names: `beast-serial` appears
  twice) is in scope; SDR-specific options are added by the tasks that add those backends.
- `--version` prints oxide1090's own version string in the reference's format.
- The parsed configuration is a typed struct; downstream tasks consume it.

## Activation Decisions (2026-10-31)

Resolved during activation from a READ-ONLY audit of `argp.c`, `argp.h`, `help.h`,
`readsb.c`, `readsb.h`, and `sdr.c` at the parity commit, with experiments run against the
reference binary.

- **Observing "identical semantics" before runtime exists: a C config-dump harness.** A
  test-only C program, `harness/config_dump.c`, unity-builds the unmodified `readsb.c`
  (`#define main readsb_real_main` + `#include "readsb.c"`, plus `sdr_ifile.c` and
  `sdr_beast.c` for their file-static state). It runs the real `configSetDefaults`,
  `parseCommandLine`, and `configAfterParse`, then dumps every configuration field as
  `name=value` text. During the audit it matched an `LD_PRELOAD` dump of the unmodified
  reference binary on 39 of 39 argument lists. The Rust side renders the same text from its
  `Config` in test code and the two are byte-compared. No test-only flag is added to either
  binary.
- **C harnesses are a flake package.** `packages.<system>.readsb-harness` builds readsb's
  objects from `readsb-src` with readsb's own CFLAGS, archives them (all except `readsb.o`,
  `sdr_ifile.o`, `sdr_beast.o`) into `libreadsb.a`, and compiles **every** `harness/*.c` into
  `$out/bin/<stem>` against it. Adding a harness program is adding a `.c` file; `flake.nix`
  does not change. The dev shells export `OXIDE1090_READSB_HARNESS=<pkg>/bin`. `.envrc`
  gains `watch_file harness/*` so direnv rebuilds when a harness changes. Task 03 adds its
  decode harnesses the same way.
- **`Config` is one top-level struct of per-subsystem sections**, mirroring C semantics
  exactly, including sentinels (`json_reliable = -13`, `preambleThreshold == 0` meaning
  unset, NULL vs `"0"` port strings). Field names are the C field names in snake_case, so the
  dump mapping is mechanical. Sections and their members are fixed in 02.7.
- **Representation.** C 0/1 flags set from the command line stay `bool` in `Config`: this is
  the parse boundary of an external format (the shared `state-representation` skill's
  config-toggle case). Multi-valued C ints become enums in Task 02 (`nfix_crc` ->
  `CrcFixMode`, `sdr_type` -> `SdrType`, `interactive`/`quiet` -> the fields as C has them).
  Consuming tasks convert toggles to domain enums at their own crate boundary.
- **libc-faithful number parsing is its own foundation crate**, `oxide1090-cparse`: `strtol`,
  `strtoll`, `strtoul`, `strtod`, `atoi`, `atof`, all prefix-parsing in the C locale (readsb
  never calls `setlocale`), including hex integers, hex floats, `inf`/`infinity`/`nan`/
  `nan(...)`, leading whitespace, and saturation. Verified against glibc through a C harness.
- **Behaviour the C build leaves undefined is reproduced as the reference build behaves on
  x86_64 and aarch64**, where that is deterministic (maintainer decision at sign-off: match
  readsb exactly, and list every such site in **one place**, the "Reproduced C undefined
  behaviour" section of `Documents/COMPAT_GAPS.md`, so the decision can be revisited
  later):
  - the `--filter-DF` shift: `1 << df` with an `int` shift count masks to 5 bits on both
    architectures, i.e. Rust `1u32.wrapping_shl(df as u32)`;
  - `--receiver-focus` reads at most 16 characters;
  - float-to-int casts are implemented once in `oxide1090-cparse`, via `cfg(target_arch)`:
    x86_64 gives `INT_MIN` for NaN or out-of-range values, aarch64 saturates (NaN -> 0).
  02.8 and 02.9 enumerate every float-to-int and out-of-range-shift site they port (option,
  C line, x86_64 result, aarch64 result) in their completion notes; 02.14 copies that list
  into the COMPAT_GAPS section, one row per site.
- **Messages.** Every stderr line readsb prints with `fprintf(stderr, ...)` during parsing goes
  through `oxide1090_log::out::err_*` (unleveled, byte-exact). The one `log_with_timestamp`
  line (`readsb starting up.`) goes through `info_ts!`. glibc diagnostics are reproduced in
  their untranslated C-locale wording; oxide1090 does not localise them (gap recorded).
  Help-text typos (`vieadsb`, the triple-R spelling of `ERROR` in the `--uuid-file` messages, the narrower `--net-connector` protocol list) are
  reproduced verbatim.
- **`argv` mutation is reproduced:** glibc's permutation is visible in `invoked by:` on
  failing runs, and `--filter-DF` truncates its own argument at the first comma (`strtok_r`),
  which is visible in the same line.
- **Binary name.** The binary is `oxide1090`; the viewer symlink is `oxide1090-viewadsb`
  (it contains `viewadsb`, so C's `strstr` rule selects the personality unchanged). Every
  string C hard-codes (`readsb version:`, `readsb starting up.`, `check readsb --usage`,
  `See 'readsb --help'`) is reproduced verbatim regardless of `argv[0]`.
- **Version string:** `readsb version: <CARGO_PKG_VERSION> oxide1090`, for example
  `readsb version: 0.1.0 oxide1090` (reproducible, no git hash).
- **After a successful parse**, the Rust binary reproduces `main` up to the end of
  `configAfterParse`, including the `No networking or SDR input selected, exiting!` exit 1.
  Where C would go on to `modesInit()`, oxide1090 emits one
  `error!("runtime not yet implemented; exiting")` line and exits 1. This is a recorded gap
  until Tasks 04 and 05.
- **`--structs`** prints the version line and nothing else in Task 02, then exits 0. Later
  tasks add their own struct lines as the types exist.
- **Host-derived values** (`num_procs` from `sched_getaffinity`, `max_fds` from
  `RLIMIT_NOFILE`) come from `/proc/self/status` (`Cpus_allowed_list`) and
  `/proc/self/limits` (`Max open files`), with no new crates and no `unsafe`. They are
  injectable for tests.
- **stderr ordering fix.** The `out::err_*` channel is buffered while diagnostic lines bypass
  that buffer, so the two can reorder. 02.4 makes the stderr channel write-through, matching
  C's unbuffered stderr.
- **Keeping the COMPAT docs in sync** is the `oxide1090-wire-compat-docs` skill's checklist
  (02.14). Every task that changes option, protocol, or output coverage gets its own
  compat-docs subtask.

## Execution Model

- Branch `task-02/cli`, in a worktree at `../oxide1090-task02`, forked from `main`. Task 03
  runs concurrently in `../oxide1090-task03` on `task-03/decode`. That branch forks from
  `task-02/cli` **after 02.2 is committed**, because Task 03 needs 02.1's difftest
  extensions and 02.2's harness package.
- Within Task 02, subtasks run strictly in number order, one IMPLEMENTATION sub-agent at a time
  in the task-02 worktree. The orchestrator reviews each (CODE-REVIEW, including running
  user-visible commands and reading the literal output) and commits it as one conventional
  commit, `feat: 02.N -- ...`, through the pre-commit hooks.
- **Hard stop after 02.2:** `flake.nix` and `.envrc` change. The maintainer re-enters the dev
  shell. The orchestrator may run `direnv allow` in each worktree (maintainer approval at
  sign-off).
- **Files Task 02 owns; Task 03 never edits them:** `flake.nix`, `flake.lock`, `.envrc`,
  `harness/Makefile`, `crates/oxide1090-difftest/**`, `crates/oxide1090-log/**`, every crate
  created here, `Documents/COMPAT_*.md`, and the new skill.
- **Files both tasks edit (merge conflicts expected, resolved mechanically at Task 03's
  rebase):** root `Cargo.toml` (`members`, `[workspace.dependencies]`), `Cargo.lock`,
  `agents.md` (workspace table, crate paragraphs), the `oxide1090-architecture` skill (Task 02
  rewrites "What exists today" and the signal/protocol layer; Task 03 only the decode layer),
  and `Documents/MASTER_PLAN.md` (each task its own row).
- **Merge:** Task 02 merges first, by fast-forward of `main`. The last commit on the branch
  marks Task 02 `Complete` in this document and in both MASTER_PLAN tables. Task 03 then
  rebases onto `main`.

## Subtasks

### 02.1 — Difftest: argv[0], environment, normalisers, harness locator

**Scope:** `crates/oxide1090-difftest/**`, root `Cargo.toml` (`[workspace.dependencies]`
entry for `oxide1090-difftest`), `Cargo.lock`, `agents.md` (difftest paragraph only).

**What:**

- `Invocation` gains two public fields:
  - `argv0: Option<OsString>`, applied with `std::os::unix::process::CommandExt::arg0`;
    `None` keeps the binary path.
  - `env: Environment`, where `pub enum Environment { Inherit, Exact(Vec<(OsString, OsString)>) }`.
    `Exact` calls `env_clear()` and then sets only the listed pairs.
- Add `Invocation::new(args, workdir)`, with defaults `stdin: None`, `timeout: 10 s`,
  `argv0: None`, `env: Environment::deterministic()`. `Environment::deterministic()` returns
  `Exact([("LC_ALL","C"), ("TZ","UTC"), ("PATH", <the current PATH>)])`. Update every
  existing construction site.
- Normalisers in `normalise.rs`, both implementing `Normalise`:
  - `LogTimestamps`: in stderr, replaces each `[YYYY-MM-DD HH:MM:SS.mmm ZONE]` prefix and the one
    space after it (a readsb `log_with_timestamp` prefix, zone being 1 or more non-`]`
    characters) with `[<timestamp>]` plus that space.
  - `VersionLine`: replaces the remainder of every line that starts `readsb version:` and a space with
    `<version>`. The C reference and oxide1090 have different version strings by design.
- `Harness::from_env()` reads `OXIDE1090_READSB_HARNESS` (a directory). It has the same error
  shape as `Reference`, plus `Harness::program(&self, name) -> Result<PathBuf, ReferenceError>`
  (the file exists and is executable).
- Add `oxide1090-difftest` to `[workspace.dependencies]`.
- Tests:
  - `argv0` reaches the child (run `/bin/sh -c 'echo "$0"'` with `argv0`);
  - `Environment::Exact` clears the environment (run `env`);
  - both normalisers, on literal byte samples taken from the reference's output;
  - `Harness::from_env` errors.

**Verification:** `direnv exec <worktree> cargo xtask ci`.

**Prohibitions:** no readsb behaviour; no external crates; do not change `compare` semantics.

**Stop:** report files and verification output.

### 02.2 — C oracle harness package (config dump, cparse oracle)

**Scope:** `flake.nix`, `flake.lock` (only if needed), `.envrc`, `harness/Makefile`,
`harness/README.md`, `harness/config_dump.c`, `harness/config_fields.inc`,
`harness/cparse_oracle.c`, `.gitattributes` / `typos.toml` (only if a hook demands it).

**What:**

- **`harness/Makefile`** (invoked by the derivation with `READSB_SRC=<readsb-src>`):
  - copies `READSB_SRC` to a writable build directory and runs **readsb's own Makefile** there
    with the same overrides as `mkReadsbReference` (`READSB_VERSION`, `DISABLE_INTERACTIVE=no`),
    so the objects carry exactly the reference's flags on each architecture;
  - reads readsb's final `CFLAGS` back out of its Makefile (`make --eval` printing rule) for
    compiling the harness programs;
  - archives every object except `readsb.o`, `sdr_ifile.o`, and `sdr_beast.o` into
    `libreadsb.a`;
  - compiles each `harness/*.c` with those `CFLAGS`, `-I<build dir> -Wno-return-type`, and
    links it against `libreadsb.a -pthread -lm -lrt -lzstd -lz -lncurses`.
- **`flake.nix`:** add `mkReadsbHarness` (a `stdenv.mkDerivation`, `src = ./harness`, the same
  `buildInputs` as `mkReadsbReference`, `READSB_SRC = readsb-src`, `dontStrip = true`) and
  expose it as `packages.<system>.readsb-harness`. Both dev shells export
  `OXIDE1090_READSB_HARNESS="${harness}/bin"`. `mkReadsbReference` is untouched.
- **`.envrc`:** add `watch_file harness/*` before `use flake .`.
- **`harness/config_dump.c`:**
  - Does the unity build described in Activation Decisions.
  - `main` calls the real static `configSetDefaults()`, `parseCommandLine(argc, argv)`, and
    `configAfterParse()`, then prints each field in `config_fields.inc` as `name=value\n`:
    integers in decimal, `double`/`float` as `%a` (hex float, exact), `char *` as
    `"<escaped>"` or `(null)`, `uuid` as 48 bytes hex.
  - It also prints `net_connectors[]` (count, then each connector's parse-set members),
    `ifile.*`, and `BeastSettings.*`.
  - `HARNESS_STAGE=defaults` stops after `configSetDefaults`; `HARNESS_STAGE=parse` stops
    after `parseCommandLine` (used by 02.8/02.9, before `configAfterParse` is ported).
  - Exit codes and stderr pass through unchanged: parse errors still `exit()` inside readsb's
    code.
- **`harness/config_fields.inc`:** one `DUMP(field)` line per **configuration** field of
  `struct _Modes`. Those are the fields assigned in `configSetDefaults`, `parse_opt`,
  `sdrHandleOption` handlers, or `configAfterParse`. Runtime-only members (pools, mutexes,
  stats, tables, eventfds, `startup_time*`, `synthetic_now`) are excluded and listed in a
  comment block at the top. The list is hand-maintained, sorted in `struct _Modes`
  declaration order.
- **`harness/cparse_oracle.c`:** reads lines `<func> <base> <input-hex>` from stdin, where
  func is one of `strtol`, `strtoll`, `strtoul`, `strtod`, `atoi`, `atof`. `base` is always
  present and ignored by `strtod`/`atoi`/`atof`; the decoded input contains no NUL byte.
  `errno` is zeroed before each call. Output, one line per input: `strtol`/`strtoll`
  `%ld %td %d` (value, consumed bytes, errno); `strtoul` `%lu %td %d`; `strtod` `%a %td %d`;
  `atoi` `%d`; `atof` `%a`.
- **Escaping in `config_dump`:** `char *` values print as `"..."` with bytes 0x20-0x7e
  (except `"` and `\`) literal and every other byte as `\xHH` (lowercase hex).
- **`harness/README.md`:** one short section listing the programs, the I/O contract of each,
  and how to rebuild. This file is durable reference material for later harness additions.

**Verification:**

- `nix build .#readsb-harness`;
- `result/bin/config_dump --lat 5 --lon 6` prints the dump and the reference's stderr;
- `HARNESS_STAGE=defaults result/bin/config_dump | wc -l`;
- `echo 'strtod 0 307831302e35' | result/bin/cparse_oracle`;
- `nix flake check --no-build`, plus `nixfmt`/`statix`/`deadnix` clean;
- `pre-commit run --all-files`.

**Prohibitions:** do not modify `mkReadsbReference` or readsb sources; no Rust changes; no
harness programs beyond these two.

**Stop:** report files and verification output. **Orchestrator then stops for the maintainer**
to re-enter the shell; the orchestrator runs `direnv allow` in both worktrees, then creates
the task-03 worktree.

### 02.3 — `oxide1090-cparse`

**Scope:** `crates/oxide1090-cparse/**`, root `Cargo.toml` (`members`,
`[workspace.dependencies]`), `Cargo.lock`, `agents.md` (workspace table row + paragraph),
`.opencode/skills/oxide1090-architecture/SKILL.md` (rewrite "What exists today"; add
`oxide1090-cparse` to Foundations).

**What:** zero-external-dependency (`oxide1090-conv` only) C-locale number parsing over
`&[u8]`.

- `strtol(input, base) -> Parsed<i64>` and `strtoll` (identical on LP64);
  `strtoul(input, base) -> Parsed<u64>`.
  - `Parsed<T> { value: T, consumed: usize, range: Range }` with
    `enum Range { InRange, Overflow, Underflow }`. `consumed` is glibc's `endptr` offset.
  - Base 0 and 2..=36 (16 accepts `0x`/`0X`). Leading `isspace` bytes and `+`/`-` are
    accepted. On overflow the value saturates and the range is set.
  - `strtoul` negation wraps, as glibc does.
- `strtod(input) -> Parsed<f64>`.
  - Accepts decimal with optional fraction and exponent (an incomplete exponent such as
    `1e` or `1e+` consumes only the mantissa), hex floats `0x<hex>[.<hex>][p<exp>]`,
    `inf`/`infinity`, and `nan`/`nan(<alnum_>*)`, all case-insensitive.
  - Decimal values are correctly rounded: scan the prefix, then use `f64::from_str` on the
    normalised slice.
  - Hex floats are rounded in-house, round-half-even, with subnormals and overflow to ±inf
    (`Range::Overflow`); an underflow to 0 or a subnormal sets `Range::Underflow`, as glibc
    sets `ERANGE`.
- `atoi(input) -> i32`: `strtol` base 10, truncated to 32 bits as glibc does (low 32 bits,
  via `to_le_bytes` destructuring). `atol` is `strtol` base 10. `atof` is `strtod`'s value.
- `c_double_to_i32_trunc(f64) -> i32` and `c_double_to_i64_trunc(f64) -> i64` reproduce C
  float-to-int casts as built: `#[cfg(target_arch = "x86_64")]` gives the integer-indefinite
  value (`MIN`) for NaN or out of range, and `#[cfg(target_arch = "aarch64")]` saturates
  (NaN -> 0). In-range values truncate via `oxide1090-conv` `RoundToZero`.
- Tests:
  - unit tests for every form above;
  - a differential test (`tests/glibc_oracle.rs`) that generates about 20,000 deterministic
    inputs (an in-test xorshift PRNG over a grammar of signs, whitespace, digits, hex
    prefixes, exponents, inf/nan spellings, and garbage suffixes), runs them through
    `cparse_oracle`, and asserts identical `value`, `consumed`, and range/errno for every
    function. It skips with a message when `OXIDE1090_READSB_HARNESS` is unset.

**Verification:** `direnv exec <worktree> cargo xtask ci` (the oracle test runs inside the dev
shell).

**Prohibitions:** no `as`; no external crates; no locale support beyond C.

**Stop:** report files, test count, and verification output.

### 02.4 — Cleanup: stderr channel write-through

Surfaced at activation (audit of `oxide1090-log` against the C startup sequence, commit
`32186f2`). `out::err_*` buffers in a `BufWriter` while diagnostic lines are written
directly, so a binary mixing `err_line` and `info_ts!` can emit them out of program order.
C's stderr is unbuffered.

**Scope:** `crates/oxide1090-log/src/out.rs`, `crates/oxide1090-log/src/lib.rs` (docs only).

**What:**

- The global stderr channel writes each `err_write`/`err_line` call straight through, one
  `write_all` per call under the channel's lock, with no `BufWriter`.
- `err_flush` stays as a no-op for API stability.
- The stdout channel keeps its buffering.
- Split `OutChannel` into `OutChannel<W>` (buffered, unchanged) and `ErrChannel<W>`
  (write-through, same method set).
- Tests: an `ErrChannel` over a shared buffer shows bytes visible immediately after `err_line`
  without flushing; ordering with a `CaptureSink` logger is preserved in program order.

**Verification:** `direnv exec <worktree> cargo xtask ci`; `cargo xtask bogus` output unchanged.

**Prohibitions:** no change to the stdout channel, levels, formats, or the logger.

**Stop:** report files and verification output.

### 02.5 — `oxide1090-cli`: option tables and help/usage rendering

**Scope:** `crates/oxide1090-cli/**` (new: `Cargo.toml`, `src/lib.rs`, `src/table.rs`,
`src/key.rs`, `src/personality.rs`, `src/help.rs`, `src/usage.rs`, `src/version.rs`,
`tests/fixtures/` if needed), root `Cargo.toml`, `Cargo.lock`, `agents.md` (row + paragraph),
the architecture skill (signal/protocol layer: `oxide1090-cli` exists, depends on `conv`,
`log`, `cparse`).

**What:**

- `key.rs`: `pub enum OptionKey`, with one variant per `Opt*` constant in `readsb.h` that has
  a default-build row, named without the `Opt` prefix (`OptLat` -> `Lat`).
- `table.rs`:
  - `pub struct OptionRow { pub name: Option<&'static str>, pub key: Option<OptionKey>,
    pub arg: Option<&'static str>, pub flags: RowFlags, pub doc: Option<&'static str> }` with
    `enum RowFlags { None, Doc, Hidden }`. A row with `name == None` is a header or doc row,
    as in `argp.h`.
  - `pub static READSB_OPTIONS: &[OptionRow]` (136 rows, help.h:61-238 with the `ENABLE_*`
    blocks removed) and `pub static VIEWADSB_OPTIONS: &[OptionRow]` (19 rows, help.h:38-59),
    transcribed byte-for-byte, including C escapes. The `--preamble-threshold` row bakes in
    the `demod_2400.h` values, and the `--ac-hash-bits` doc keeps the literal
    `AIRCRAFT_HASH_BITS`.
- `personality.rs`:
  - `pub enum Personality { Readsb, Viewadsb }` with `Personality::from_argv0(&OsStr)`, a
    substring search for `viewadsb` over the raw bytes;
  - `Personality::options()`;
  - `prog_doc()`: readsb's prologue string, with the `Build options:` line rendered for the
    current target (x86_64 ends `Build options:` plus one trailing space; aarch64 ends
    `Build options: SC16Q11_TABLE_BITS=8`; read readsb.c:2515-2534 and Makefile:58-60);
  - viewadsb's prologue, with the `vieadsb` typo.
- `help.rs`: `render_help(personality, argv0_basename) -> Vec<u8>`, implementing argp.c:26-51
  exactly:
  - `maxlen` is the maximum `len(name) + (arg ? 1 + len(arg) : 0)` over named rows,
    **including hidden rows**, plus 2;
  - rows render as `"  " + pad(tmp, maxlen + 8) + doc`;
  - headers and doc rows render as `"\n" + doc + "\n"`; hidden rows are skipped;
  - the synthesised `--help`/`--usage` rows, then credits (help.h:26-32), then
    `Report bugs to ...`;
  - the `Usage:` line has one trailing space.
- `usage.rs`: `render_usage(personality, argv0_basename) -> Vec<u8>`, implementing
  argp.c:53-75:
  - the wrap check runs after each appended option (`len(buf) - col0 > 78 - maxlen`);
  - the indent is `len("Usage: " + name)`;
  - the output ends `" \n"`.
- `version.rs`: `pub const VERSION_STRING: &str`, in the format `readsb version: <X>`, with
  `<X>` = `<CARGO_PKG_VERSION> oxide1090`. `pub fn basename(argv0: &[u8]) -> &[u8]`
  returns the bytes after the last `/` (an empty result if `argv0` ends in `/`).
- Tests (`tests/help_usage.rs`):
  - byte-compare `render_help`/`render_usage` against the C reference's `--help`/`--usage`
    for argv0 values `readsb`, `oxide1090`, `/usr/bin/viewadsb`, `/usr/bin/oxide1090-viewadsb`,
    `xviewadsby`, `/home/viewadsb/bin/readsb`,
    `VIEWADSB`, `viewads`, `a/b/`, and the empty string, captured live via `oxide1090-difftest`
    with `argv0` set;
  - unit tests for `from_argv0`, `basename`, and `maxlen` (55 readsb, 34 viewadsb).

**Verification:** `direnv exec <worktree> cargo xtask ci`.

**Prohibitions:** no parsing logic; no `Config`; table text not "fixed" or reflowed; no
external crates.

**Stop:** report files, test count, and verification output.

### 02.6 — `oxide1090-cli`: the getopt_long engine

**Scope:** `crates/oxide1090-cli/src/getopt.rs`, `src/lib.rs`, `src/console.rs`,
`crates/oxide1090-cli/tests/getopt.rs`.

**What:**

- `console.rs`: `pub trait Console { fn out(&mut self, bytes: &[u8]); fn err(&mut self,
  bytes: &[u8]); fn log_timestamped(&mut self, message: &str); }`, plus
  `pub struct BufferConsole` (records out and err bytes, renders `log_timestamped` as
  `[<timestamp>] <message>\n`) for tests. The production implementation lives in the binary
  (02.11).
- `getopt.rs`: `pub struct Getopt` over an owned `Vec<Vec<u8>>` argv (so permutation and
  `--filter-DF` truncation mutate it), with
  `next(&mut self, rows, console) -> Option<GetoptEvent>`, where
  `enum GetoptEvent { Option { row: usize, arg: Option<Vec<u8>> }, Error }`. Positionals are
  exposed afterwards via `remaining()`. It must reproduce glibc 2.44 `getopt_long` with
  optstring `""` and `long_opts` built from every named row in table order (hidden rows and
  the duplicate `beast-serial` rows included, `val` = row index):
  - **Matching:** an exact name match wins; otherwise collect every row whose name starts
    with the typed text (before any `=`). If exactly one matches, use it. If more than one
    matches and they differ in `has_arg` or `val`, the option is ambiguous; in this table
    every row has a distinct `val`, so any multi-match is ambiguous. Matching is
    case-sensitive.
  - **Arguments:** `--name=value` (an empty value is allowed) or, for required-argument rows,
    the next argv element, **unconditionally**, even if it is `--` or starts with `--`. A
    no-argument row given `=x` is an error.
  - **Single dash:** a `-x...` element (not `-`, not `--`) reports `invalid option -- 'x'`
    for its first character.
  - **Permutation:** by default non-options are skipped and later swapped behind processed
    options with glibc's `exchange` (block swap preserving internal order). If
    `POSIXLY_CORRECT` is in the injected environment, scanning stops at the first non-option.
    A failing option is not moved. `--` ends option scanning and is itself moved to the front
    of the non-option block. Reproduce every row of the vector table below.
  - **Diagnostics**, each written to `console.err` and prefixed by the raw argv0, a colon, and a space:
    - `unrecognized option '<typed text including =value>'\n`
    - `option '<typed text including =value>' is ambiguous; possibilities: '--a' '--b'\n`,
      with candidates in table order, each preceded by a space;
    - `option '--<full name>' requires an argument\n`
    - `option '--<full name>' doesn't allow an argument\n`
    - `invalid option -- '<c>'\n`

  Permutation vectors (args -> argv tail as printed by `invoked by:`):

  | Args                              | Permuted                          |
  | --------------------------------- | --------------------------------- |
  | `a b --quiet c --bogus d`         | `--quiet a b c --bogus d`         |
  | `a --quiet b --lat 5 c d --bogus` | `--quiet --lat 5 a b c d --bogus` |
  | `a b c --quiet`                   | `--quiet a b c`                   |
  | `a --quiet --bogus`               | `--quiet a --bogus`               |
  | `a b -- --quiet c`                | `-- a b --quiet c`                |
  | `a --quiet b -- c --lat`          | `--quiet -- a b c --lat`          |
  | `a b --lat 5 --quiet --quiet c`   | `--lat 5 --quiet --quiet a b c`   |
  | `a --lat`                         | `a --lat`                         |
  | `--device-type=none foo --quiet`  | `--device-type=none --quiet foo`  |

- `lib.rs`: `pub fn argp_parse(...)`, implementing argp.c:77-173 around `Getopt`:
  - the `argv[1]` special cases (`-V`/`--version` to `console.err` as `VERSION_STRING\n`;
    `-?`/`--help` and `--usage` to `console.out`), each returning
    `ArgpOutcome::Exit(if argc == 2 { 0 } else { 1 })`;
  - the `Try` line (readsb argp.c:141, raw argv0 in both slots) after any
    getopt error;
  - a handler callback `FnMut(OptionKey, Option<&[u8]>, &mut Console) -> HandlerResult`
    (`Continue`, `Unknown`, `Exit(u8)`); `Unknown` ends parsing with failure;
  - positionals end parsing with failure, silently;
  - returns `ArgpOutcome::{Parsed, Failed, Exit(u8)}`.
- Tests: every row of the vector table; every diagnostic form; prefixes (`--quie`, `--la=5`,
  `--stats` exact vs `--stat` ambiguous, `--beast-seri` listing `'--beast-serial'` twice,
  `--net-` listing every `--net-*` name, `--device` resolving to `--device-type`); `--`
  handling (`--lat -- --lon 5`); `POSIXLY_CORRECT`.

**Verification:** `direnv exec <worktree> cargo xtask ci`.

**Prohibitions:** no option semantics (the handler is a test stub here); no `Config`.

**Stop:** report files, test count, and verification output.

### 02.7 — `Config` types, defaults, and the dump renderer

**Scope:** `crates/oxide1090-cli/src/config/**` (new: `mod.rs`, one file per section),
`src/host.rs`, `src/lib.rs`, `crates/oxide1090-cli/tests/support/c_dump.rs`,
`crates/oxide1090-cli/tests/defaults.rs`.

**What:**

- `pub struct Config` holds one field per section, plus `personality: Personality`. The
  sections are `DecodeConfig`, `ReceiverConfig`, `NetConfig`, `JsonConfig`, `GlobeConfig`,
  `DeviceConfig` (including `IfileConfig` and `BeastConfig`, mirroring the file-static `ifile`
  and `BeastSettings`), `ApiConfig`, `DebugConfig`, and `HostConfig` (`num_procs`, `max_fds`,
  `max_fds_api`, `max_fds_net`).
- Every field in `harness/config_fields.inc` appears in exactly one section, using the C name
  in snake_case (`fUserLat` -> `f_user_lat`, `nfix_crc` -> `nfix_crc`), assigned by these
  rules, in order:
  1. a field whose setting option is in the help `Network options` group goes to `NetConfig`;
     one set by `Modes-S Beast`, `GNS HULC`, or `ifile` options, or `sdr_type`/gain/freq, goes
     to `DeviceConfig`;
  2. `debug_*`, `verbose`, `*_focus`, `devel`-only knobs, and `messageRateMult` go to
     `DebugConfig`;
  3. `json_*`, `db_file`, `prom_file`, binCraft, and output-file knobs go to `JsonConfig`;
     globe, heatmap, state, trace, and `acHashBits` knobs go to `GlobeConfig`; `api*` goes
     to `ApiConfig`;
  4. location, range, reliability, and persistence fields go to `ReceiverConfig`;
  5. everything else (decode knobs, display, stats, `auto_exit`) goes to `DecodeConfig`.

  The resulting field-to-section table goes into `config/mod.rs`'s module docs.
- C types map exactly: `int` -> `i32`, `int8_t` -> `i8`, `uint32_t` -> `u32`, `int64_t` ->
  `i64`, `double` -> `f64`, `float` -> `f32`, `char *` -> `Option<Vec<u8>>`, 0/1 flags ->
  `bool`, `nfix_crc` -> `CrcFixMode { Off, OneBit, TwoBit }`, `sdr_type` -> `SdrType`
  (`None`, `ModesBeast`, `Gns`, `Ifile`, plus the compiled-out variants, so `SDR type '<x>'
  not recognized` can name them), `ifile.input_format` -> `IfileFormat`,
  `net_connectors` -> `Vec<NetConnector>`.
- `host.rs`: `pub struct HostLimits { pub num_procs: i32, pub rlimit_nofile: RlimitNofile }`
  and `HostLimits::detect()`, reading `/proc/self/status` and `/proc/self/limits`.
- `Config::defaults(personality, &HostLimits, console)` implements `configSetDefaults`
  (readsb.c:139-287) and `sdrInitConfig`, including the `max_fds` warnings and clamps.
- `tests/support/c_dump.rs`: `render_c_dump(&Config) -> Vec<u8>`, producing exactly
  `config_dump`'s format. This is test code only.
- `tests/defaults.rs`: `HARNESS_STAGE=defaults config_dump` vs `render_c_dump` of
  `Config::defaults` with the same detected `HostLimits`, byte-identical, for both
  personalities (argv0 `readsb` and `viewadsb`).

**Verification:** `direnv exec <worktree> cargo xtask ci`.

**Prohibitions:** no option handlers; no post-parse logic; no field outside
`config_fields.inc`; no section beyond the list.

**Stop:** report files, test count, and verification output.

### 02.8 — Option handlers: General group and sub-grammars

**Scope:** `crates/oxide1090-cli/src/handlers/mod.rs`, `src/handlers/general.rs`,
`src/handlers/debug.rs`, `src/handlers/devel.rs`, `src/lib.rs`,
`crates/oxide1090-cli/tests/handlers_general.rs`.

**What:**

- `parse_opt` (readsb.c, the `switch (key)`) for every `OptionKey` whose row is in the
  `General options` group (67 rows, hidden ones included), plus `--debug` (29 letters, the
  unknown-letter warning, `debug_ACAS enabled!`) and `--devel` (39 case-insensitive,
  `strsep`-comma-split keywords; unknown keywords and missing values are ignored silently).
  Each option uses the exact C parse function via `oxide1090-cparse`, with the same clamps,
  messages, narrowing (`(int8_t)atoi`, int32 ms intervals), and repeat behaviour.
- The parse-time exits: `--write-state-every` below 59 s (message, `HandlerResult::Exit(1)`,
  no tail); `--snip` returns `HandlerResult::Snip(level)`, which `argp_parse` surfaces as
  `ArgpOutcome::Snip(i32)`.
- `--filter-DF` truncates its own argv element at the first comma, then prints
  `filter-DF: ...`.
- Tests: one per option for value parsing and repeat behaviour, plus each message. A
  `config_dump` differential test per option over a fixed list of valid, invalid, edge, and
  repeated values, comparing exit code, stderr (normalised by `LogTimestamps` and
  `VersionLine`), and the dump.

**Verification:** `direnv exec <worktree> cargo xtask ci`.

**Prohibitions:** no Network/device options; no `configAfterParse` logic.

**Stop:** report files, test count, and verification output.

### 02.9 — Option handlers: Network, device groups, connectors, uuid

**Scope:** `crates/oxide1090-cli/src/handlers/net.rs`, `src/handlers/connector.rs`,
`src/handlers/device.rs`, `src/handlers/mod.rs`,
`crates/oxide1090-cli/tests/handlers_net.rs`.

**What:**

- Every `Network options` row (50).
- `make_net_connector`, with the slot rules, floating `silent_fail`/`uuid=` tokens, the
  double-`address` typo, port 65536 accepted, the 23 accepted protocols, and the narrower
  error list verbatim. The viewadsb first-connector overwrite.
- `--uuid` and `--uuid-file` (one 48-byte read, byte 47 forced to NUL, messages without a
  trailing newline, never fatal).
- `--receiver-focus`.
- The device groups via `sdrHandleOption`: `--device-type` (case-insensitive match, the
  supported-types listing, `ERROR: Unknown device type:<x>`), the `AFTER the --device-type`
  error, the mismatch error, `beastHandleOption`, and the ifile options. Repeats as in C.
- Tests and per-option `config_dump` differential tests, as in 02.8.

**Verification:** `direnv exec <worktree> cargo xtask ci`.

**Prohibitions:** no `configAfterParse` logic; no socket or device code.

**Stop:** report files, test count, and verification output.

### 02.10 — `configAfterParse` and `parseCommandLine`

**Scope:** `crates/oxide1090-cli/src/after_parse.rs`, `src/gain.rs`,
`src/parse_command_line.rs`, `src/lib.rs`, `crates/oxide1090-cli/tests/after_parse.rs`.

**What:**

- `pub fn parse_command_line(argv, &HostLimits, env, console) -> CommandLine`, implementing
  readsb.c:2494-2576:
  - personality selection;
  - the viewadsb pre-seed;
  - `argp_parse`;
  - on failure, the `Error parsing ...` line and `invoked by:` plus a space and the permuted, mutated argv,
    then `CommandLine::Exit(1)`;
  - on success, `invoked by:`, `console.log_timestamped("<readsb|viewadsb> starting up.")`,
    and `VERSION_STRING`.
- `pub fn after_parse(config, &HostLimits, console) -> AfterParse { Run(Config) | Exit(u8) }`,
  implementing all 20 steps of `configAfterParse` (readsb.c:2578-2783) in order, with
  `parseGainOpt` in `gain.rs`. In the default build `auto*` prints
  `autogain not supported for non rtl-sdr devices`; the RTL-SDR branch is not reachable here.
- Tests: each step's derivation and message, and `config_dump` differential tests for the
  derived fields (trace sizing, `json_reliable`, location rounding, `outline_json`, flush
  clamps, `net_only`, `max_fds_*`).

**Verification:** `direnv exec <worktree> cargo xtask ci`.

**Prohibitions:** no I/O beyond what C performs at this point; no `mkdir` (that is `main`
after config, Task 08/09).

**Stop:** report files, test count, and verification output.

### 02.11 — The `oxide1090` binary

**Scope:** `crates/oxide1090/**` (new: `Cargo.toml` with `[[bin]] name = "oxide1090"`,
`src/main.rs`, `src/console.rs`, `src/snip.rs`), root `Cargo.toml`, `Cargo.lock`, `agents.md`
(row + paragraph), the architecture skill (the binary).

**What:**

- `main`:
  1. `oxide1090_log::init_from_env()`;
  2. `--structs` as `argv[1]` prints `VERSION_STRING` to stderr, then exits 0;
  3. `parse_command_line` with `HostLimits::detect()` and `LogConsole`;
  4. enable `oxide1090-log` categories for each set `debug_*` field via
     `Category::from_debug_letter`;
  5. `after_parse`;
  6. on `Run`, `error!("runtime not yet implemented; exiting")` and exit 1;
  7. flush `out` before returning `ExitCode`.
- `console.rs`: `LogConsole` implements `Console` (`out` -> `out::write`, `err` ->
  `out::err_write`, `log_timestamped` -> `info_ts!`).
- `snip.rs`: `snipMode` (readsb.c:1368-1382) over stdin/stdout through `out::write`. It
  returns exit 0 after `ArgpOutcome::Snip`.
- argv from `std::env::args_os()`, as raw bytes via `OsStrExt`.

**Verification:** `direnv exec <worktree> cargo xtask ci`. Run and read the literal output of
`oxide1090 --help`, `--usage`, `--version`, `--bogus`, `--lat 5 --lon 6`, an
`oxide1090-viewadsb` symlink with `--help`, and `--snip 5 < fixture`.

**Prohibitions:** no runtime subsystems; no new options.

**Stop:** report files and verification output, including the literal outputs above.

### 02.12 — Differential tests: binary vs reference

**Scope:** `crates/oxide1090/tests/difftest_cli.rs`, `crates/oxide1090/Cargo.toml`
(dev-dependency on `oxide1090-difftest`), `crates/oxide1090/tests/fixtures/` (snip input).

**What:**

- `env!("CARGO_BIN_EXE_oxide1090")` vs `Reference::from_env()`, with
  `Environment::deterministic()` and identical `argv0` on both sides, comparing with
  `compare_with(&[&LogTimestamps, &VersionLine])`.
- Cases, all for argv0 `readsb`, `oxide1090`, `/usr/bin/viewadsb`, and
  `/usr/bin/oxide1090-viewadsb` where meaningful (the same argv0 on both sides; the C
  reference run as `oxide1090` must print `Usage: oxide1090`, which is the point):
  - `--help`, `-?`, `--usage`, `--version`, `-V`, each alone and with an extra argument;
  - the argv0 matrix from 02.5;
  - every getopt diagnostic;
  - positionals, `-`, `--`, and the permutation vectors;
  - each `parse_opt` error message (connector errors, device-type errors, the order
    dependency, `--write-state-every`);
  - `--uuid-file` with a missing file;
  - the no-input exit (`readsb`, `--device-type=none`);
  - `--snip` over a fixture.
- Excluded, and why:
  - any argument list that parses successfully **and** selects an input, because the
    reference would start its runtime;
  - `--structs` beyond its exit code and first line.

**Verification:** `direnv exec <worktree> cargo xtask ci`.

**Prohibitions:** no normaliser beyond `LogTimestamps` and `VersionLine`; no case that starts
the reference's runtime.

**Stop:** report files, the test list, and verification output.

### 02.13 — Differential tests: generated argument-list corpus

**Scope:** `crates/oxide1090-cli/tests/corpus.rs`, `crates/oxide1090-cli/tests/support/gen.rs`.

**What:**

- A deterministic generator (in-test xorshift, fixed seeds) producing 5,000 argument lists
  from both option tables:
  - random rows, prefix abbreviations (unique and ambiguous), `=` and separate-argument forms;
  - values from a per-arg-type grammar (valid, out of range, hex, `nan`/`inf`, empty, garbage
    suffixes);
  - repeats, device-type ordering, connector strings, `--debug`/`--devel` strings;
  - occasional positionals.
- For each list:
  - run `config_dump` with the list, and in process run `parse_command_line` + `after_parse`
    with a `BufferConsole` and the same `HostLimits`;
  - compare exit code, stderr (normalised), and `render_c_dump` vs the dump.
- For lists that fail parsing, additionally run the Rust binary and the reference binary and
  compare the full captures.
- Lists that would make the reference block (`--snip` reading stdin) get stdin `/dev/null`.

**Verification:** `direnv exec <worktree> cargo xtask ci`; report the runtime of this test.

**Prohibitions:** no tolerance; no skipping of mismatching lists (a mismatch is a bug, which
is fixed or becomes a numbered cleanup subtask).

**Stop:** report files, the mismatch count (must be 0), and verification output.

### 02.14 — COMPAT documents and the `oxide1090-wire-compat-docs` skill

**Scope:** `Documents/COMPAT_COVERAGE.md`, `Documents/COMPAT_GAPS.md`,
`.opencode/skills/oxide1090-wire-compat-docs/SKILL.md`, `agents.md` (skills table row).

**What:**

- `COMPAT_COVERAGE.md`:
  - an **Options** table (all 129 rows plus `--help`, `--usage`, `--version`, `-V`, `-?`,
    `--structs`) with columns Option, Group, Status, Owning task, Evidence. The Status
    vocabulary is `Not started` / `Parsed` / `Implemented` / `Verified`, where `Verified`
    names the differential test;
  - a **Protocols** table (every `--net-connector` protocol and port option);
  - an **Outputs** table (every file and stream readsb writes).

  After this task every option is `Parsed` or `Verified` at the parse level, and every
  protocol and output is `Not started` with its owning task.
- `COMPAT_GAPS.md`: numbered entries `GAP-NNN`, each giving the behaviour, why it differs,
  the owning task (or "permanent"), and evidence. Initial entries:
  - the version string;
  - runtime not implemented;
  - `--structs` content;
  - untranslated glibc diagnostics;
  - the binary name (`oxide1090`, not `readsb`; symlinks are Task 12);
  - a **"Reproduced C undefined behaviour"** section: one table, one row per site (option,
    C file:line, what C leaves undefined, x86_64 result, aarch64 result, what a fix would
    look like), from 02.8/02.9's lists, plus the filter-DF shift and the receiver-focus
    cap. This is the single place the maintainer reviews to revisit the copy-vs-fix
    decision;
  - compiled-out SDR options.
- Skill `oxide1090-wire-compat-docs` (frontmatter `name`/`description`, "Use ONLY when
  working in the oxide1090 repository AND ..."). Checklist:
  1. any change to option, protocol, or output coverage updates `COMPAT_COVERAGE.md` in the
     same commit;
  2. any intentional difference gets a `GAP-NNN` entry before the commit lands;
  3. `Verified` requires a named differential test;
  4. a closed gap is marked closed with its commit, never deleted;
  5. every task from 03 on carries a compat-docs subtask;
  6. the stop conditions.

**Verification:** `cargo xtask markdown`, `typos`, `pre-commit run --all-files`.

**Prohibitions:** no other markdown files.

**Stop:** report files and verification output.

### 02.16 — Cleanup: rustdoc warning in `oxide1090-cli`

Surfaced during 02.7 (the implementer ran `cargo doc`): `key.rs:71` links the public
`OptionKey` docs to the private module (`[module documentation](self)`), so
`cargo doc -p oxide1090-cli` warns (`rustdoc::private_intra_doc_links`), introduced in 02.5
(`e2af5fc`). Impact: documentation only; `cargo xtask ci` does not run rustdoc, so nothing
catches it.

**Scope:** `crates/oxide1090-cli/src/key.rs` (docs only).

**What:** replace the private intra-doc link with prose, or move the explanation onto
`OptionKey` itself.

**Verification:** `cargo doc -p oxide1090-cli --no-deps` produces no warnings;
`cargo xtask ci`.

**Scheduling:** any time before 02.15; it touches no file another subtask edits.

### 02.17 — Cleanup: silent time zone fallback, as glibc

Surfaced in 02.11 (reviewing the binary's literal output against the reference with
`TZ=UTC` on a host with no `/usr/share/zoneinfo`). `oxide1090-log` emits a `warn!` line
(`oxide1090-log: local time zone unavailable, using UTC: ...`) when `oxide1090-tz` falls
back to UTC. glibc falls back silently, so oxide1090's stderr gains a line C never prints.
This is common in containers that set `TZ` without shipping zoneinfo. The behaviour was
introduced by 01.9 (`52ad744`).

**Scope:** `crates/oxide1090-log/src/logger.rs` (and its tests).

**What:** `maybe_warn_fallback` emits at `Level::Debug` instead of `Level::Warn`, with the
same wording, so the reason is still visible with `OXIDE1090_LOG=debug`. Update the doc
comments and tests.

**Verification:** `cargo xtask ci`; `TZ=UTC target/debug/oxide1090 --lat 5 --lon 6` shows
no extra line (on a host without zoneinfo) and the same stderr shape as the reference;
`OXIDE1090_LOG=debug` shows the reason.

**Scheduling:** before 02.12, whose differential tests run with `TZ=UTC`.

### 02.15 — Completion bookkeeping

**Scope:** this document, `Documents/MASTER_PLAN.md`.

**What:** fill in the Completion Notes. After review, `Pending merge`; then, as the last
commit on the branch, `Complete` in this document and both MASTER_PLAN tables, followed by
`git merge --ff-only` on `main`.

**Verification:** `pre-commit run --all-files`; the two tables agree.

**Stop:** report.

## C Reference Sources

`argp.c`, `argp.h`, `help.h`, `readsb.c` (`parse_opt`, `configSetDefaults`,
`configAfterParse`, `parseCommandLine`, `make_net_connector`, `parseGainOpt`, `snipMode`,
`main` up to `modesInit`), `readsb.h` (option enum, `struct _Modes`), `sdr.c`
(`sdrHandleOption`, `sdrInitConfig`), `sdr_beast.c` and `sdr_ifile.c` (option handlers,
`initConfig`), `demod_2400.h` (preamble constants), `Makefile` (build-option defines).

## Completion Notes

Environment note for every subtask: this machine has no network, so `cargo xtask ci`'s
`deny` step cannot fetch the advisory database. Each subtask ran the full `ci` sequence
with `cargo deny --locked --offline check` in its place (all other steps unchanged). A
networked `cargo xtask ci` run is owed before the merge.

### 02.1

- `Invocation` gained `argv0` and `env: Environment` (`Inherit` / `Exact`), plus
  `Invocation::new` and `Environment::deterministic()`; `LogTimestamps` and `VersionLine`
  normalisers; `Harness::from_env` / `program`.
- Deviation: `ReferenceError::NotSet` / `NotUnicode` now carry the variable name
  (`{ var }`), and `NotADirectory` / `NotAFile` were added, so one error type serves both
  locators. No caller outside the crate used the old variants.
- Tests: 245 workspace tests (nextest), up from 216.

### 02.2

- `readsb-harness` builds readsb's objects with readsb's own Makefile (exact reference
  flags), reads its final `CFLAGS` back, archives everything but `readsb.o`, `sdr_ifile.o`,
  `sdr_beast.o` into `libreadsb.a`, and compiles every `harness/*.c` against it.
- `config_fields.inc`: 232 entries (230 fields, connectors, uuid); `HARNESS_STAGE=defaults`
  prints 241 lines including `ifile.*` and `BeastSettings.*`. Added `beast_serial` and
  `beast_baudrate` (set by the Beast option handler); excluded `net_connectors_size`
  (capacity only) and the compiled-out `enable_agc` / `ppm_error`.
- Prettier treats `.inc` as HTML and reflowed the field list, so `harness/config_fields.inc`
  is excluded from the pre-commit hooks in `flake.nix`.
- `config_dump` stderr and exit code matched the reference byte-for-byte on every error case
  tried (unknown/ambiguous/missing-argument options, connector errors, device-order errors,
  `--write-state-every`).

### 02.3

- `oxide1090-cparse`: `strtol`/`strtoll`/`strtoul`/`strtod`/`atoi`/`atol`/`atof` returning
  `Parsed { value, consumed, range }` (`Range::{InRange, Overflow, Underflow, InvalidBase}`),
  plus the per-architecture `c_double_to_i32_trunc` / `c_double_to_i64_trunc`.
- glibc 2.44 facts reproduced, all confirmed by the oracle:
  - with `_GNU_SOURCE` (readsb's build), base 0 and 2 accept a `0b`/`0B` prefix;
  - a prefix with no digit after it (`0x`, `0b`) converts as the lone `0`;
  - `ERANGE` on underflow only when the result is tiny **and** inexact, with tininess judged
    after rounding. A small in-house big integer decides exactness for decimal input.
  - `nan(...)` payloads are not observable through `%a`, so they are not reproduced.
- Differential test: 32,322 generated and boundary cases through `cparse_oracle`, 0
  mismatches; four deliberately broken rules were each caught before being reverted.
- The aarch64 cast branch compiles only on aarch64 and has not been run here (no
  cross toolchain); owed with the first aarch64 CI run.
- Tests: 303 workspace tests.

### 02.4

- New `ErrChannel<W>` (write-through: one `write_all` per `write`/`line` call under the
  lock; a `line` is a single write even past the 1 KiB stack buffer) backs the global
  `err_*` functions; `OutChannel` (stdout) keeps its buffering; `err_flush` stays for API
  stability. An ordering test shares one recorder between an `ErrChannel` and a `Logger`
  and checks program order.
- `cargo xtask bogus` / `help` output unchanged. Tests: 309 workspace tests.

### 02.5

- `oxide1090-cli` created with:
  - `OptionKey` (128 variants);
  - `READSB_OPTIONS` (136 rows, 129 named, 128 distinct names) and `VIEWADSB_OPTIONS` (19
    rows, 16 named), generated from `help.h` with the `ENABLE_*` blocks removed;
  - `Personality`, with a per-target `prog_doc`;
  - `VERSION_STRING` (`readsb version: 0.1.0 oxide1090`), `basename`, `render_help`,
    `render_usage`, and the helper `argp_maxlen`.
- `tests/help_usage.rs`: `--help` and `--usage` byte-identical to the C reference for ten
  argv0 values (`readsb`, `oxide1090`, `/usr/bin/viewadsb`, `/usr/bin/oxide1090-viewadsb`,
  `xviewadsby`, `/home/viewadsb/bin/readsb`, `VIEWADSB`, `viewads`, `a/b/`, empty). A
  one-character table change was shown to fail it.
- Plan correction: the x86_64 readsb `prog_doc` is 50 bytes (the plan said 47; the text was
  right).
- readsb's own help-text misspellings (`inteval`, `continously`, `evey`) are allowed in
  `typos.toml` rather than escaped in the source.
- The crate declares no dependencies yet (machete); `conv`, `log`, and `cparse` arrive with
  the parser.
- Tests: 351 workspace tests.

### 02.6

- `Console` / `BufferConsole`; `Getopt` (glibc `_getopt_internal_r` with optstring `""`:
  `first_nonopt` / `last_nonopt`, the `exchange` block swap, `--` handling, exact-then-prefix
  long matching, short-cluster state) with `Ordering::{Permute, RequireOrder}`; `argp_parse`
  with `HandlerResult` / `ArgpOutcome`.
- The reference never disagreed with the plan or audit. A failing option is swapped before
  it is processed, as in glibc (`a --quiet --bogus` -> `--quiet a --bogus`); `--=x` is
  ambiguous across all 129 named rows.
- Differential tests (7) against the reference under several argv0 values compare the
  getopt diagnostic plus `Try` line, and the permuted argv against `invoked by:`, plus
  `POSIXLY_CORRECT` and the `argv[1]` special cases. A mutated message was shown to fail them.
- The enum is named `Ordering` (it shadows `std::cmp::Ordering` only if imported unqualified).
- Tests: 409 workspace tests.

### 02.7

- `Config` with nine sections (`decode` 29, `receiver` 11, `net` 49 plus connectors and
  uuid, `json` 22, `globe` 22, `device` 18 plus `ifile` and `beast`, `api` 3, `debug` 72,
  `host` 4), covering `config_fields.inc` exactly. The full field-to-section table and the
  placement decisions are in `config/mod.rs`'s docs.
- Orchestrator overrides of the mechanical rule 1:
  - `sdr_buf_size` and `sdr_buf_samples` go to `DeviceConfig`;
  - `decode_threads` goes to `DecodeConfig`;
  - `api*` goes to `ApiConfig` by rule 3.
- Flags only ever set to 0 or 1 are `bool`. Fields holding other values stay integers
  (`debug_lastStatus`, `onlyBin`, `trace_hist_only`, `dump_compressionLevel`, `gainStartup`,
  `json_location_accuracy`). Six scoped `#[expect(clippy::struct_excessive_bools)]`.
- `HostLimits::detect` reads `/proc/self/status` and `/proc/self/limits`. C's `strerror`
  text for a failed `getrlimit` is not knowable from `/proc`, so it uses glibc's `EINVAL`
  text, as a documented constant.
- `Config::defaults` reproduces `configSetDefaults` + `sdrInitConfig`. Both personalities'
  defaults dumps are byte-identical to `config_dump` (241 lines), and C's low-fd warning was
  reproduced byte-for-byte under `ulimit -n 40`.
- For 02.9/02.10: the viewadsb default connector is modelled by `after_parse` pushing it when
  no connector was given. That is equivalent to C's stash-in-slot-0 with count 0, because the
  first user connector overwrites slot 0.
- Cleanup 02.16 recorded (rustdoc private-link warning from 02.5).
- Tests: 437 workspace tests.

### 02.8

- `parse_opt` dispatches 66 of the 67 General-group rows (`--device-type` sits under the
  General header but goes through `sdrHandleOption`, so it is 02.9's), plus `--debug` (29
  letters) and `--devel` (39 keywords). New helpers: `handlers/c_conversions.rs` (C
  narrowing, `nearbyint`, double-to-float) and `handlers/tokenize.rs` (`strsep` on comma).
- `--filter-DF` truncates its argv element where `strtok_r` writes the first NUL (after the
  first token), as the audit found; the plan's "first comma" wording was loose.
- Float-to-int and UB sites (for 02.14's COMPAT_GAPS section).
  - Float-to-int through `c_double_to_i64_trunc` (x86_64: `INT64_MIN`; aarch64: saturate,
    NaN -> 0) at `--interactive-ttl` (readsb.c:1801), `--auto-exit` (1824), `--stats-every`
    (1827), `--range-outline-hours` (1833), `--heatmap` (1853), `--write-state-every`
    (1883), `--write-json-every` (1895), `--jaero-timeout` (1904), `--json-trace-interval`
    (1955), and `--devel mlatForceInterval` (2303).
  - `--stats-every`'s `int64_t` multiply overflows at 1827 (wrapping, matches x86_64; the
    aarch64 result for 1e30 is unverified).
  - The `--filter-DF` shift (1770) masks the count mod 32 on both targets.
  - `--receiver-focus` (2182-2191) reads at most 16 characters.
  - Implementation-defined narrowing (GCC wraps) is kept: `--freq` (1707), the
    `(int8_t)atoi` options (1900, 1945, 1948), `--dump-beast` level (1868), and `--devel`
    `lastStatus` (2206), `afterGroundTransitionHighRes` (2288), `forwardMinMessages` (2309).
- **C crash found:** a parse failure after `--write-json-globe-index` segfaults inside
  `cleanup_and_exit` (exit 139, after printing both tail lines; reproduced on the reference
  binary). oxide1090 exits 1 with identical stderr. Not reproduced: it is a crash, not
  argument handling. Recorded for COMPAT_GAPS (02.14); the vector shape is excluded from the
  differential tests with a comment. Raised with the maintainer.
- For 02.10: `parse_command_line` must pre-seed the viewadsb fields (`viewadsb`, `net`,
  `net_only`, `interactive`, `quiet`, `net_connector_delay`) before `argp_parse`, as C does.
  The tests emulate this today.
- Differential (`HARNESS_STAGE=parse`): 2,988 vectors, 0 mismatches. Two deliberate breaks
  were each caught. Tests: 491 workspace tests.

### 02.9

- All 50 Network-group rows: `net.rs` (48), `connector.rs` (`make_net_connector`, with the
  slot rules, floating tokens, the double-`address` typo, port 65536 accepted, and the
  narrower protocol error list verbatim) and `uuid.rs` (`--uuid`, `--uuid-file`).
- `device.rs`: `--device-type`, the order and mismatch errors, 8 Beast options and 3 ifile
  options (both `beast-serial` rows identical). Plan correction: the option is
  `--beast-mlat-off`, not `--beast-mlat-timestamp-off`.
- The viewadsb default connector: the Vec starts empty, and `after_parse` (02.10) pushes the
  default when it is still empty. This is equivalent to C's stash in slot 0 with count 0.
- Float-to-int and narrowing sites for COMPAT_GAPS (02.14), all readsb.c unless noted:
  - `(int64_t)(1000*atof)` stored into int32 at `--net-heartbeat` (1971), `--net-ro-interval`
    (1977), `--net-ro-interval-beast-reduce` (1980), and `--net-beast-reduce-interval`
    (2048; the 15000 cap sees the narrowed value);
  - `(int64_t)` casts at `--net-json-port-interval` (2070), `--api-shutdown-delay` (2085),
    `--net-vrs-interval` (2105), and `--net-connector-delay` (2163);
  - float narrowing at `--net-beast-reduce-filter-alt` (2038) and
    `--net-beast-reduce-filter-dist` (2041, a single-precision multiply);
  - `atoi*1024` signed overflow at `--sdr-buffer-size` (2117);
  - `(int)strtoll` at `--beast-baudrate` (`sdr_beast.c:110`);
  - `atoi` truncation at `--net-ro-size` (1974), `--net-buffer` (2108), and
    `--decode-threads` (2132).
- `tests/support/parse_diff.rs`: the `--uuid-file` errors have no trailing newline, so C
  glues `invoked by:` onto the same line; the splitter handles it.
- Orchestrator fixes made while reviewing:
  - readsb's `ERRROR` spelling allowed in `typos.toml` and `.dictionary.txt`;
  - the stale 02.8 test asserting that Network options are unhandled removed;
  - a neighbouring test message corrected.
- Differential: 4,645 vectors, 0 mismatches; two deliberate breaks were each caught.
  Tests: 567 workspace tests.

### 02.10

- `parse_command_line` (`CommandLine::{Parsed, Exit, Snip}`, with
  `ParseEnv { posixly_correct }`), `after_parse` (`AfterParse::{Run, Exit}`), and
  `parse_gain_opt`.
- All 20 `configAfterParse` steps are ported in C order. The viewadsb default connector is
  built by running the real `--net-connector` handler on `127.0.0.1,30005,beast_in`. C's
  `int` overflows wrap (`traceLastMax` rounding, `flush_size * 2`, `trackExpireMax`).
- The `__arm__`-only (32-bit) block is skipped, since the targets are x86_64 and aarch64.
- `parse_gain_opt` includes the RTL-SDR `auto` branch and the `!gainArg` branch, which the
  default build cannot reach from the command line. Their unit tests are derived from the C
  source and not yet checked against C (no gain harness); this is owed with the RTL-SDR
  backend (Task 11).
- The C segfault (02.8) is wider than first recorded: `readsb --write-json-globe-index` alone
  crashes on the `No networking ...` exit path too. It stays a recorded gap.
- Differential (full `configAfterParse` stage): 4,798 vectors comparing exit status, the full
  dump, and all of stderr (after `LogTimestamps` and `VersionLine`), with 0 mismatches. Six
  deliberate breaks were each caught. Tests: 653 workspace tests.

### 02.11

- The `oxide1090` binary:
  - `main` follows readsb's `main` up to `configAfterParse` (`--structs` as `argv[1]`,
    `parse_command_line`, `--debug` letters enabling `oxide1090-log` categories,
    `after_parse`, then the runtime-not-implemented exit 1), returning `ExitCode` after
    flushing;
  - `LogConsole`;
  - `snip.rs` (`snipMode`, independent of how stdin is chunked; an unpaired trailing byte is
    dropped, as `getchar` at EOF does).
- Literal side-by-side output against the reference (argv0 `oxide1090`, `TZ=UTC`,
  `LC_ALL=C`) was read: `--help`, `--usage`, `--bogus`, the `oxide1090-viewadsb` symlink's
  `--help`, and `--snip` are byte-identical. `--version` and `-V extra` differ only in the
  version text. `--lat 5 --lon 6` differs only in the version text and timestamp, plus one
  extra time-zone fallback line, which became cleanup 02.17. `--structs` prints only the
  version line, by design.
- `readsb starting up.` goes through `info_ts!`, so `OXIDE1090_LOG=warn` suppresses it where
  C always prints it (the logging design; noted for COMPAT_GAPS).
- The `oxide1090-cli` paragraph in `agents.md` was stale ("no parsing yet") and was updated
  during review.
- Tests: 669 workspace tests.

### 02.17

- The time-zone fallback note is emitted at `Debug`, once (`maybe_note_fallback`). It is
  checked again from `set_level`, so a level applied by `init_from_env` after construction
  still surfaces it. `TZ=UTC` without zoneinfo now matches the reference's stderr shape; with
  `OXIDE1090_LOG=debug` the reason is still printed.

### 02.16

- `OptionKey`'s docs no longer link to the private module; `cargo doc -p oxide1090-cli
  --no-deps` is warning-free.

### 02.12

- `crates/oxide1090/tests/difftest_cli.rs` (with modules under `tests/difftest_cli/`):
  24 tests comparing 624 cases between the `oxide1090` binary and the C reference.
  - Each case uses the same argv0 on both sides, the deterministic environment, and
    `LogTimestamps` and `VersionLine`, and compares exit status, stdout, stderr and files.
  - Covered: help/usage/version (with the argv0 matrix), every getopt diagnostic,
    permutation (also under `POSIXLY_CORRECT`), every `parse_opt` error, `--uuid-file`, the
    no-input exit, `--snip` over four fixtures at five levels, and `--structs` (first line
    only).
- 0 mismatches.
- Exclusions, each commented: any list that parses and selects an input (C would start its
  runtime), and any viewadsb list that parses (C would connect).
- The known gap has its own test, `compat_gap_c_segfaults_after_write_json_globe_index`: C
  dies with SIGSEGV, while oxide1090 exits 1 with identical output.
- Tests: 696 workspace tests.

### 02.13

- `tests/corpus.rs` and `tests/support/gen.rs`: 5,000 deterministic argument lists (4,000
  readsb, 1,000 viewadsb, alternating `readsb`/`oxide1090`-style argv0 values).
- Every list is compared against `config_dump` (default stage): exit code, normalised
  stderr, and the full dump.
- The 2,523 lists that exit while parsing are also compared between the reference binary
  and the `oxide1090` binary, on full captures.
- Outcome mix: 1,573 parsed, 904 exited in `configAfterParse`, 2,523 exited while parsing,
  with about 40 distinct error shapes. 0 mismatches, in 3.5 s.
- `--snip` and `--write-json-globe-index` are excluded under every spelling (stdin, and the
  C segfault gap). A deliberate argv0 change produced 2,370 mismatches before it was
  reverted.
- Tests: 698 workspace tests.

### 02.14

- `Documents/COMPAT_COVERAGE.md` has four tables:
  - Options: 135 rows (128 options with `--beast-serial` once, the five argv[1] forms,
    `--structs`, and the viewadsb personality). Help, usage, version and `--snip` are
    `Verified`; every other option is `Parsed`, with the covering tests named.
  - Protocols: 45 rows.
  - Outputs: 32 rows, with an Evidence column.
  - Status vocabulary.
- `Documents/COMPAT_GAPS.md`:
  - GAP-001 to GAP-009: version string, runtime not implemented, `--structs`, unlocalised
    glibc diagnostics, binary name, the `--write-json-globe-index` segfault, `starting up`
    suppression, compiled-out SDR options, and the unverified RTL-SDR gain branch.
  - "Reproduced C undefined behaviour": one 40-row table, the single place to revisit the
    copy-vs-fix decision. It includes the four `configAfterParse` int overflows from 02.10.
    C line numbers and cited test names were re-checked.
- New skill `oxide1090-wire-compat-docs` (the checklist), plus its row in `agents.md`.
- Owning tasks the plans do not name were assigned from where the C code consumes each
  option. Open question for the maintainer: `rangeDirs.gz` is listed under 09 (it is written
  into the state directory), but PLAN_08 also names it.

### Workspace state at the end of Task 02

- New crates: `oxide1090-cparse`, `oxide1090-cli`, and the `oxide1090` binary. The
  `readsb-harness` C oracle package provides `config_dump` and `cparse_oracle`.
- 698 tests (nextest) plus doc tests, all passing under the CI sequence with
  `deny --offline`.
- Differential evidence:
  - `--help`/`--usage` byte-identical for ten argv0 values;
  - 624 binary-vs-reference cases;
  - 2,988, 4,645 and 4,798 handler and post-parse vectors against `config_dump`;
  - 5,000 generated lists;
  - 32,322 glibc number-parsing cases.
  All have 0 mismatches.
- Owed: a networked `cargo xtask ci` run (the `deny` step's advisory fetch); the first
  aarch64 run (the cast branches and the `Build options:` line).
