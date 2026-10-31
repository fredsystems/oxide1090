# PLAN_02_CLI.md — Task 02: Command-Line Parity

## Status

`Stub`. Depends on: 01.

## Goal

Accept every command-line option of the C reference with identical semantics and produce
byte-identical `--help`, `--usage`, and `--version` output, for both the `readsb` and
`viewadsb` personalities. Establish the compatibility coverage and gap documents.

## Durable Decisions

- Hand-written parser in its own crate (`oxide1090-cli`); no `clap`. It reproduces the C
  shim in `argp.c` on top of GNU `getopt_long` semantics:
  - unambiguous long-option prefixes are accepted; ambiguous ones are errors;
  - `--opt=value` and `--opt value` both work;
  - `--help`, `--usage`, `--version`, `-V`, `-?` are recognised only as `argv[1]`, and exit
    with status 1 when extra arguments follow;
  - positional arguments are errors;
  - unknown options print the reference's two-part error and exit 1.
- Per-option repeat behaviour is reproduced exactly: overwrite (most), append
  (`--net-connector`), accumulate (`--debug`, `--devel`), reset (`--filter-DF`), first-wins
  (`--stats`).
- Order-dependent options are reproduced: Beast/SDR options before `--device-type` are
  errors, with the reference's message.
- The option table is data (one source of truth) from which the parser, `--help`, and
  `--usage` are generated. `--help` is not wrapped (matches the shim).
- `viewadsb` personality selected by `argv[0]` containing `viewadsb`, with its 16-option table,
  pre-seeded `127.0.0.1,30005,beast_in` connector, and different help prologue.
- Undocumented behaviours included: `--structs` (prints oxide1090's own struct sizes; exact
  output is not a compatibility surface), `--snip`, every `--devel=` keyword (unknown keywords
  silently ignored), `--db-file=tar1090` / `none` / empty-string handling, the `--uuid-file`
  raw 48-byte read, `--receiver-focus` dash stripping, `--json-trace-interval` side effects
  on trace chunk sizing.
- Only the default-build option table (129 rows) is in scope; SDR-specific options are added
  by the tasks that add those backends.
- `--version` prints oxide1090's own version string in the reference's format.
- The parsed configuration is a typed struct; downstream tasks consume it.

## Scope Summary

- `oxide1090-cli` crate: option table, parser, help/usage generation, typed `Config`,
  post-parse validation mirroring `configAfterParse` (lat/lon range, ports, clamps).
- `oxide1090` binary crate producing `readsb`, with `viewadsb` dispatch; exits after
  parsing for now (or runs nothing) — behaviour beyond parsing arrives in later tasks.
- `Documents/COMPAT_COVERAGE.md` and `Documents/COMPAT_GAPS.md` (option, protocol, and
  output coverage versus the reference) and the `oxide1090-wire-compat-docs` skill.
- Differential tests via `oxide1090-difftest`: help/usage/version output, error messages and
  exit codes for malformed input, and a generated corpus of argument lists.

## Decide at Activation

- How to observe "identical semantics" for options that only affect runtime behaviour before
  that behaviour exists (likely: compare a normalised dump of the parsed configuration,
  produced by a test-only flag on both sides, or defer those assertions to the owning task).
- Whether the parsed `Config` is one struct or per-subsystem sections.
- Exact process for keeping COMPAT_* docs in sync (the new skill's checklist).

## C Reference Sources

`argp.c`, `argp.h`, `help.h`, `readsb.c` (`parse_opt`, `configSetDefaults`,
`configAfterParse`, `parseCommandLine`, `make_net_connector`, `parseGainOpt`), `readsb.h`
(option enum, `struct _Modes`), `sdr.c` (`sdrHandleOption`).
