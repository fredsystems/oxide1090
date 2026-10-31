# PLAN_09_STATE.md — Task 09: Persistent State

## Status

`Stub`. Depends on: 06, 08.

## Goal

Read and write `--write-state` directories in the C reference's format so a host can move
from C readsb to oxide1090 and back without losing aircraft or traces.

## Durable Decisions

- Bidirectional compatibility is required (maintainer decision). oxide1090 writes
  `blob_XX.zstl` files that the C reference at the parity commit loads without warnings, and
  loads files the C reference writes.
- `oxide1090-state` serialises `struct aircraft`, `stateChunk` scalars, `fourState`
  (`struct state` + `struct state_all`) byte-for-byte per the GCC x86_64 / aarch64 layouts
  from spike 01.11, including the zeroed `zeroStart..zeroEnd` region and pointer fields
  written as zero.
- Magic numbers, chunk headers (`compressed_len`, `uncompressed_len`), zstd framing,
  256-blob sharding by hash bucket stride, legacy non-`.zstl` read path, `rangeDirs.gz`.
- Comparison is on decompressed payloads.

## Scope Summary

- `oxide1090-state`, the misc/upkeep thread integration, `--write-state`,
  `--write-state-every`, `--write-state-only-on-exit`.
- Round-trip tests: C writes, oxide1090 reads and writes, C reads; and the reverse.

## Decide at Activation

- Handling of build-flag-dependent layouts (`TRACKS_UUID`, `WITH_UUIDS`): cargo features
  mirroring the Makefile switches, or out of scope.
- Whether the `replicate_state.sh` getState / replaceState protocol lands here or stays in the
  backlog.

## C Reference Sources

`globe_index.c` (`save_blob`, `load_blob`, `writeInternalState`, `readInternalState`,
`load_aircraft`), `track.h`, `readsb.h`, `aircraft.h`.
