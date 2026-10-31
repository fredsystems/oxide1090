# PLAN_12_PACKAGING.md — Task 12: Packaging and Side-by-Side Soak

## Status

`Stub`. Depends on: 01-11.

## Goal

Ship oxide1090 as a drop-in replacement package and prove it in production alongside C
readsb.

## Durable Decisions

- Installed binary is `readsb` with a `viewadsb` symlink, so existing systemd units,
  `/etc/default/readsb`, and Docker images work unchanged.
- Man pages generated with `help2man` from `--help`, as the Debian packaging does.

## Scope Summary

- Nix package, Debian packaging equivalent to `debian/`, Dockerfile equivalent.
- A 7-day soak running C readsb and oxide1090 side by side on the same live feed, comparing
  every output continuously; differences beyond expected noise are bugs.

## Decide at Activation

- Release process, versioning scheme, and artifact targets.
- Which sdr-enthusiasts container images to integrate with first.

## C Reference Sources

`debian/`, `Dockerfile`, `Makefile`.
