# PLAN_07_NET_OUTPUTS.md — Task 07: Tracking-Dependent Network Outputs

## Status

`Stub`. Depends on: 05, 06.

## Goal

Port the network outputs that read aircraft state, byte-identical to the C reference:
`beast_reduce_out`, `beast_reduce_plus_out`, all `sbs_out` variants (plain, mlat, jaero,
prio, replay, including the field 19/20 mlat-server semantics and the port auto-derivation),
`json_out` (`--net-json-port`), `vrs_out`, and the garbage port.

## Durable Decisions

- SBS output lives in `oxide1090-proto-sbs` (encode side); VRS and JSON position output reuse
  `oxide1090-json`.
- `reduce_forward` decisions come from tracking exactly as in `track.c`.

## Scope Summary

- Encoders, wiring into the writers from Task 05, the related options
  (`--net-beast-reduce-*`, `--net-sbs-reduce`, `--net-json-port-*`, `--net-vrs-interval`,
  `--net-garbage`, `--forward-mlat`, `--forward-mlat-sbs`).
- Differential tests on corpus replays for every output port.

## Decide at Activation

- Nothing recorded yet.

## C Reference Sources

`net_io.c` (`modesSendSBSOutput`, `jsonPositionOutput`, `writeJsonToNet`, reduce logic),
`track.c` (reduce forwarding), `json_out.c` (`generateVRS`).
