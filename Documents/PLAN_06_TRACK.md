# PLAN_06_TRACK.md — Task 06: Tracking and Aircraft Database

## Status

`Stub`. Depends on: 03, 05.

## Goal

Port aircraft tracking and the aircraft database so that `aircraft.json`, generated from
identical input on a deterministic replay, is byte-identical to the C reference.

## Durable Decisions

- `oxide1090-track`: aircraft table (slab/arena storage replacing the C slab allocator),
  data-source priority and staleness (`will_accept_data` / `accept_data`), CPR pairing and
  global/local decode selection, `speed_check`, position reliability counters, duplicate
  and discard caches, receiver position estimation and bad-receiver handling, stale-aircraft
  removal with the sharded sweep and all expiry rules.
- `oxide1090-db`: `aircraft.csv.gz` loader keeping the raw decompressed buffer and offsets,
  as C does; `sanitize()` reproduced exactly; reload on mtime change; military ranges.
- `oxide1090-json` and `oxide1090-fmt` are introduced here with the minimum needed to emit
  byte-exact `aircraft.json` (`sprintAircraftObject`); the remaining JSON files are Task 08.
- The `struct aircraft` field set is designed with Task 09 (bidirectional state
  compatibility) in mind, using the layouts captured in spike 01.11.

## Scope Summary

- The crates above, the json thread writing `aircraft.json`, `--write-json`,
  `--write-json-every`, `--db-file`, `--db-file-lt`, all tracking-related options.
- Differential tests on corpus replays comparing `aircraft.json` byte-for-byte.
- Benchmarks: `trackUpdateFromMessage` throughput, stale removal.

## Decide at Activation

- In-memory representation of `struct aircraft` (Rust-native with explicit serialisation to
  the C layout, versus a layout-compatible struct) — informed by spike 01.11 and Task 09.
- How to make `now`-dependent fields deterministic in comparisons (replay clock).

## C Reference Sources

`track.c`, `track.h`, `aircraft.c`, `aircraft.h`, `receiver.c`, `json_out.c`
(`sprintAircraftObject`, `generateAircraftJson`), `util.c`, `readsb.h`.
