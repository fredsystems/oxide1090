# PLAN_04_SIGNAL.md — Task 04: Signal Path (ifile)

## Status

`Stub`. Depends on: 02, 03.

## Goal

Port the sample-to-message path — IQ conversion, the magnitude buffer ring, the 2.4 MS/s
demodulator, Mode A/C demodulation — with the `ifile` backend, so that `--device-type ifile`
replay of a recording produces output identical to the C reference at equal or better
samples-per-second.

## Durable Decisions

- Crates: `oxide1090-convert` (UC8, SC16, SC16Q11 converters, lookup tables, DC filter),
  `oxide1090-demod` (`demodulate2400`, `demodulate2400AC`), `oxide1090-sdr` (backend trait,
  magnitude-buffer ring, sample-drop accounting, `ifile`).
- The magnitude buffers keep readsb's trailing-sample padding so the demodulator's
  deliberate read past the nominal end is a safe in-bounds read.
- `SC16Q11_TABLE_BITS` becomes a compile-time constant selected by target architecture, as
  the Makefile does.
- The simulated replay clock (`synthetic_now`) is reproduced exactly; differential tests run
  without `--throttle` and with `--decode-threads=1`.
- Drop accounting that feeds the adaptive preamble threshold is reproduced exactly.

## Scope Summary

- The three crates, wired into the binary for `--device-type ifile` with `--ifile`,
  `--iformat`, `--throttle`.
- An output channel sufficient to compare against the reference (decide below).
- Benchmarks for converters and the demodulator, compared against C.

## Decide at Activation

- Which output is the comparison surface before Task 05 exists (likely a minimal
  `--raw` stdout path or the decoded-message observation chosen in Task 03).
- Ring buffer synchronisation primitive (Mutex + Condvar mirroring the C design, or an SPSC
  ring with identical drop semantics).
- Corpus recordings to use (from the maintainer's RTL-SDR captures).

## C Reference Sources

`convert.c`, `demod_2400.c`, `sdr.c`, `sdr_ifile.c`, `readsb.c` (`decodeEntryPoint`, buffer
handling), `util.c` (time helpers, `receiveclock_ms_elapsed`), `oneoff/convert_benchmark.c`.
