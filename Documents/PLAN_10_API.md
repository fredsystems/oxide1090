# PLAN_10_API.md — Task 10: HTTP API

## Status

`Stub`. Depends on: 06, 08.

## Goal

Port the `--net-api-port` HTTP API with identical endpoints, query grammar, response bodies
(JSON and binCraft, optional zstd), and headers, at equal or better request throughput.

## Durable Decisions

- `oxide1090-api`: hand-written minimal HTTP/1.x server (no external HTTP crate), one epoll
  instance per worker thread, the listening socket shared with `EPOLLEXCLUSIVE` via
  `rustix`, keep-alive handling as in C.
- A dedicated update thread builds a double-buffered snapshot (lon-sorted entries with
  pre-rendered JSON and binCraft) published atomically, as `apiUpdateEntryPoint` does.
- zstd responses via the approved libzstd exception, level 2.

## Scope Summary

- Every query selector and filter in `parseFetch`, `jv2`, `?status`, `include_version`,
  `--api-shutdown-delay`, `--tar1090-use-api`.
- `checkapi.sh` passes against oxide1090; differential tests compare response bodies.
- Benchmarks: requests per second for representative queries versus C.

## Decide at Activation

- Nothing recorded yet.

## C Reference Sources

`api.c`, `api.h`, `json_out.c` (shared rendering), `checkapi.sh`, `README-api.md`.
