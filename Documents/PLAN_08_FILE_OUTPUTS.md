# PLAN_08_FILE_OUTPUTS.md — Task 08: File Outputs

## Status

`Stub`. Depends on: 06.

## Goal

Port every file written under `--write-json` and `--write-globe-history`, byte-identical
(after decompression) to the C reference: `receiver.json`, `stats.json`, `status.json`,
`stats.prom` / `--write-prom`, `outline.json`, `clients.json`, `receivers.json`,
`aircraft.binCraft` (+ `.zst`, `.gz`), `history_N.json`, globe index files
(`globe_XXXX.json`, `.binCraft`, `globeMil_*`), traces (`trace_recent_*`, `trace_full_*`,
permanent history).

`rangeDirs.gz` is not this task's: Task 09 owns the file (C reads and writes it in the state
directory alongside the internal state and loads it at startup), and Task 06 owns updating
the range data as positions arrive. Task 08 reads that data to render `outline.json`.

## Durable Decisions

- `oxide1090-bincraft`: hand-packed encoder reproducing the GCC bitfield layout recorded in
  `Documents/reference/c_layouts/`.
- `oxide1090-stats`, `oxide1090-globe` (globe index including the special tiles, trace
  storage with `fourState` chunking and zstd-compressed `stateChunk`s, `mark_legs`).
- Every write uses the C reference's `.readsb_tmp` + `rename` pattern.
- gzip via `flate2` with the `zlib-rs` backend; zstd via the `zstd` crate (approved libzstd
  exception). Comparison is on decompressed bytes.

## Scope Summary

- The crates and threads (json, globeJson, globeBin, misc) producing these files, and all
  related options.
- Differential tests per file on corpus replays.

## Decide at Activation

- Heatmap and ACAS logs: here or backlog.
- Thread pool design for sharded work (C uses a custom pool; Rust may use `std::thread::scope`
  with per-thread scratch buffers).

## C Reference Sources

`json_out.c`, `globe_index.c`, `stats.c`, `aircraft.c` (`toBinCraft`), `api.c`
(binCraft header), `readsb.c` (json threads), `util.c` (zstd helpers).
