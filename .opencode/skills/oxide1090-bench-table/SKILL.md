---
name: oxide1090-bench-table
description: Use ONLY when working in the oxide1090 repository AND touching a performance-sensitive area with an entry in the catalogue below, or adding a new benchmark for one. Names which benchmark file, bench IDs, and C reference counterpart cover each area. The generic before/after capture procedure, regression threshold, and recording format live in the shared performance-benchmarks skill -- this skill is the oxide1090-specific catalogue that skill points back to.
---

# oxide1090: benchmark catalogue

This skill is the **oxide1090-specific lookup table** for the generic
`performance-benchmarks` policy. When a change touches a benchmarked area,
find the row below and follow the procedure in `performance-benchmarks`.

If no row covers the code being changed, the agent MUST add a benchmark as
part of the task **before** proceeding with the change (see "When no
benchmark exists" in `performance-benchmarks`), then add a row here in the
same commit.

## The rule that is specific to this repo

oxide1090 must be **as fast or faster than C readsb**. That means every
benchmarked area is measured against the C reference on **identical input**,
not just against oxide1090's own previous run:

- Build the C reference once (`nix build .#readsb-reference`, Task 01.12) and
  pin the binary path used for comparison runs.
- Feed both implementations the exact same corpus input (IQ recording, Beast
  dump, or synthetic vector) for the area under test.
- Record both numbers in the completion report, not just the before/after
  delta against oxide1090's own prior run.
- A regression against oxide1090's own baseline follows the 15% threshold in
  `performance-benchmarks`. Falling behind the C reference on a path the
  relevant `PLAN_NN_*.md` stub calls out as benchmarked is a correctness-bar
  miss, not a tolerable regression, and is a stop-and-ask.

## Catalogue

Each task that adds a benchmark adds a row here in the same commit.

Every bench is a Criterion bench (`harness = false`) whose IDs are the C bench
IDs in `harness/README.md`, and each writes its input to
`target/bench-inputs/<program>.bin` in the C program's format. To compare,
run the Rust bench once (`cargo bench -p <crate> --bench <file>`, which
writes the input), then
`$OXIDE1090_READSB_HARNESS/<program> target/bench-inputs/<program>.bin <iterations>`.
Criterion reports the time of one pass over the records; ns/op is that time
divided by the record count (4096 for bits, crc, and modeac; 1000 for the icao
test and add IDs). `icao_expire` is one call per iteration.

| Area                                          | Bench file                                            | Bench IDs                                                                                                                                   | C counterpart                                                                                   |
| --------------------------------------------- | ----------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------- |
| Bit-field extraction (`oxide1090-bits`)       | `crates/oxide1090-bits/benches/getbits.rs`            | `getbits_9_32`, `getbits_25_56`, `getbit_33`, `getbits_at`, `getbit_at`                                                                     | `harness/bench_bits.c`: `getbit` / `getbits` (`mode_s.h`)                                       |
| Mode S CRC (`oxide1090-crc`)                  | `crates/oxide1090-crc/benches/crc.rs`                 | `modes_checksum_56`, `modes_checksum_112`, `diagnose_one_bit_hit`, `diagnose_one_bit_miss`, `diagnose_two_bit_hit`, `diagnose_two_bit_miss` | `harness/bench_crc.c`: `modesChecksum`, `modesChecksumDiagnose` (`crc.c`)                       |
| ICAO address filter (`oxide1090-icao-filter`) | `crates/oxide1090-icao-filter/benches/icao_filter.rs` | `icao_test_hit`, `icao_test_miss`, `icao_add`, `icao_expire`                                                                                | `harness/bench_icao.c`: `icaoFilterTest`, `icaoFilterAdd`, `icaoFilterExpire` (`icao_filter.c`) |
| Mode A to Mode C (`oxide1090-modeac`)         | `crates/oxide1090-modeac/benches/modeac.rs`           | `mode_a_to_mode_c`                                                                                                                          | `harness/bench_modeac.c`: `modeAToModeC` (`mode_ac.c`)                                          |

## When to stop and ask

- The area being changed is performance-sensitive but no row covers it and
  no `PLAN_NN_*.md` stub calls it out as benchmarked either. Stop and ask
  whether a benchmark is in scope for this task.
- The C reference cannot be driven with the same input as the Rust side
  (e.g. the comparison surface does not exist yet for the area under test).
  Surface this; do not substitute a same-implementation-only comparison
  silently.
- A benchmarked area falls behind the C reference after a change that was
  not expected to affect it. That is a regression against the compatibility
  bar in `Documents/MASTER_PLAN.md`, not routine noise.
