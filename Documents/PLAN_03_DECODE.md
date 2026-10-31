# PLAN_03_DECODE.md — Task 03: Decoding Core

## Status

`Stub`. Depends on: 01.

## Goal

Port the Mode S / ADS-B decoding core so that, for every frame in the corpus, the decoded
message is identical to the C reference, at equal or better throughput.

## Durable Decisions

- One crate per concern: `oxide1090-bits` (bit-field extraction equivalent to `getbits` /
  `getbit`, fixed `[u8; 14]` buffers, no allocation), `oxide1090-crc` (CRC-24 and the
  syndrome error-correction tables), `oxide1090-cpr`, `oxide1090-modeac`, `oxide1090-modes`
  (`decodeModesMessage` and the extended squitter decoders), `oxide1090-commb` (score-all
  BDS inference), `oxide1090-icao-filter`, plus `oxide1090-time` if decode needs the clock.
- The CRC error tables are ported algorithm-for-algorithm (`prepareSubtable`,
  `flagCollisions`, ordering) and verified by dumping both tables and comparing them.
- CPR is ported from `cpr.c`, including the reasonableness checks in relative decoding and
  the O(1) surface quadrant selection. `sdre-rust-adsb-parser`'s NL table and airborne global
  decode may be reused after verification; its surface algorithm may not.
- `sdre-rust-adsb-parser` is a reference and test-vector source only; no deku, no per-message
  allocation, no tokio in the decode path.
- Hot paths get benchmarks compared against the C reference on identical input; regression
  threshold per `performance-benchmarks`.

## Scope Summary

- The crates above, with `cprtests.c` vectors and the `sdre-rust-adsb-parser` vectors as unit
  tests.
- A test-only way to observe decoded messages from both implementations (decide below).
- Creation of `fredsystems/oxide1090-corpus` with the maintainer's captures, if not created
  by an earlier task.

## Decide at Activation

- How the C reference exposes decoded messages for comparison (candidates: `--debug` output
  modes, a Beast-in to raw-out round trip, or a small C test harness linked against
  readsb's objects built by the flake).
- Whether `Modes.fixDF` / `--aggressive` 2-bit correction tables are built eagerly or lazily.
- Benchmark harness choice (`divan` vs `criterion`).
- Outcome of spike 01.14 item 1 if any float formatting is involved.

## C Reference Sources

`mode_s.c`, `mode_s.h`, `crc.c`, `crc.h`, `cpr.c`, `cpr.h`, `cprtests.c`, `comm_b.c`,
`mode_ac.c`, `icao_filter.c`, `ais_charset.c`, `fasthash.c`, `geomag.c` (if needed),
`readsb.h` (`struct modesMessage`).
