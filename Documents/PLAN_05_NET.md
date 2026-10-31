# PLAN_05_NET.md — Task 05: Event Loop and Stream Protocols

## Status

`Stub`. Depends on: 02, 03.

## Goal

Port the network backbone and the stream protocols that do not consult aircraft state:
the epoll event loop, listeners, client lifecycle, net-connectors, flushing and
backpressure, Beast in/out (including readsb extensions, ping/pong, receiver IDs, UUIDs),
raw/AVR in/out, SBS in (all variants), heartbeats. Outputs must be byte-identical to the C
reference for identical input.

## Durable Decisions

- `oxide1090-reactor`: event loop directly on `rustix` epoll and eventfd. No `mio`.
- Codec crates do encode/decode only: `oxide1090-proto-beast`, `oxide1090-proto-raw`,
  `oxide1090-proto-sbs`. `oxide1090-net` owns sockets, services, clients, writers, connectors.
- Thread model mirrors readsb: the decode thread owns the network epoll; the optional
  `--decode-threads` pool and its three locks (decode, track, output) are reproduced.
- Behaviours reproduced exactly: flush on `--net-ro-size` or `--net-ro-interval`; forced zero
  flush interval for live SDRs; half-drop backpressure and the 5 s / 15 s disconnect rules;
  read-side discard under load; connector DNS resolution off-thread with no long-term cache
  and re-resolution after disconnect; failover addresses; exponential backoff; TCP options
  (`TCP_NODELAY`, keepalive 20/2/3); Unix socket listeners; heartbeat payloads; the
  `round(sqrt(signal) * 255)` signal byte; 24-bit ping arithmetic and RTT smoothing;
  receiver ID derivation via `fasthash64` of the proxy string.
- `--net-receiver-id`, `--net-ingest` ingest behaviours are in scope.

## Scope Summary

- The crates above; the binary runs `--net`/`--net-only` with Beast/raw/SBS-in listeners and
  connectors and Beast/raw outputs.
- Difftest harness extension: serve corpus Beast streams to both implementations over TCP
  and capture every output port.
- Benchmarks: Beast framing/encoding throughput, end-to-end ingest messages per second
  compared against C.

## Decide at Activation

- Which outputs need to wait for Task 07 because they read aircraft state (confirm the split:
  `beast_reduce`, `sbs_out*`, `json_out`, `vrs`, garbage).
- How to make network timing deterministic enough for byte comparison (likely: compare the
  concatenated byte stream per connection, not packet boundaries).
- Whether the UAT-in path is stubbed or deferred (backlog).

## C Reference Sources

`net_io.c`, `net_io.h`, `anet.c`, `threadpool.c`, `readsb.c` (thread setup, main loops),
`receiver.c`, `fasthash.c`.
