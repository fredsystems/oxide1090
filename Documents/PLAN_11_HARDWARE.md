# PLAN_11_HARDWARE.md — Task 11: Hardware (RTL-SDR and Beast Serial)

## Status

`Stub`. Depends on: 04, 05.

## Goal

Support live RTL-SDR dongles and Mode-S Beast / GNS HULC serial receivers with the C
reference's options and behaviour, without linking any C library.

## Durable Decisions

- `oxide1090-sdr-rtlsdr` wraps `rtl-sdr-rs` (pure Rust on `nusb`), used as-is and pinned;
  Renovate never auto-merges it. Options: `--device`, `--gain` (including the
  `auto[-verbose][,...]` autogain grammar and the `setGain` file hook), `--freq`, `--ppm`,
  `--enable-agc`, `--enable-biastee`, `--sdr-buffer-size`.
- `oxide1090-sdr-beast`: serial device opened with `rustix`, arbitrary baud (3 Mbaud default)
  via `termios2` / `BOTHER`, Beast option bytes as in `sdr_beast.c`; no `serialport` crate.
- These backends are enabled by default cargo features; the option table gains their rows,
  matching a C build with the corresponding Makefile switches.

## Scope Summary

- The two crates, wiring into `--device-type rtlsdr|modesbeast|gnshulc`.
- Autogain logic ported exactly.
- Live side-by-side comparison against C on the maintainer's hardware.

## Decide at Activation

- How to test without hardware in CI (recorded USB traffic, or hardware-only test suite).
- Whether the RTL-SDR ARM zero-copy workaround has an equivalent concern with `nusb`.

## C Reference Sources

`sdr_rtlsdr.c`, `sdr_beast.c`, `sdr.c`, `readsb.c` (`parseGainOpt`, `checkSetGain`, autogain).
