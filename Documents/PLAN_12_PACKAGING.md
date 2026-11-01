# PLAN_12_PACKAGING.md — Task 12: Packaging and Side-by-Side Soak

## Status

`Stub`. Depends on: 01-11.

## Goal

Ship oxide1090 as a drop-in replacement package and prove it in production alongside C
readsb.

## Durable Decisions

- The installed binary is `oxide1090`, with an `oxide1090-viewadsb` symlink, so it installs
  alongside C readsb. Each installer may offer `readsb` -> `oxide1090` and `viewadsb` ->
  `oxide1090-viewadsb` symlinks (or equivalent), so existing systemd units,
  `/etc/default/readsb`, and Docker images can work unchanged when oxide1090 replaces readsb.
- Man pages generated with `help2man` from `--help`, as the Debian packaging does.

## Scope Summary

- Nix package, Debian packaging equivalent to `debian/`, Dockerfile equivalent.
- A 7-day soak running C readsb and oxide1090 side by side on the same live feed, comparing
  every output continuously; differences beyond expected noise are bugs.

## Decide at Activation

- Per installer (Nix, Debian, Docker): whether and how to offer the `readsb`/`viewadsb`
  symlinks, and how they coexist with an installed C readsb package.
- Side-by-side runtime collisions the binary name does not solve: listening ports, the
  `--write-json` / `--write-state` / globe-history directories, systemd unit names, and
  `/etc/default/readsb`. Decide whether oxide1090 ships its own unit and defaults file.

- Release process, versioning scheme, and artifact targets.
- Which sdr-enthusiasts container images to integrate with first.

## C Reference Sources

`debian/`, `Dockerfile`, `Makefile`.
