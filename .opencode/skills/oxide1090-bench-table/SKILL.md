---
name: oxide1090-bench-table
description: Use ONLY when working in the oxide1090 repository AND touching a performance-sensitive area with an entry in the catalogue below, or adding a new benchmark for one. Names which benchmark file, bench IDs, and C reference counterpart cover each area. The generic before/after capture procedure, regression threshold, and recording format live in the shared performance-benchmarks skill -- this skill is the oxide1090-specific catalogue that skill points back to.
---

# oxide1090: benchmark catalogue

This skill is the **oxide1090-specific lookup table** for the generic
`performance-benchmarks` policy. When a change touches a benchmarked area,
find the row below and follow the procedure in `performance-benchmarks`.

If no row covers the code being changed, the agent MUST add a benchmark as
part of the task **before** proceeding with the change (see "When no
benchmark exists" in `performance-benchmarks`), then add a row here in the
same commit.

## The rule that is specific to this repo

oxide1090 must be **as fast or faster than C readsb**. That means every
benchmarked area is measured against the C reference on **identical input**,
not just against oxide1090's own previous run:

- Build the C reference once (`nix build .#readsb-reference`, Task 01.12) and
  pin the binary path used for comparison runs.
- Feed both implementations the exact same corpus input (IQ recording, Beast
  dump, or synthetic vector) for the area under test.
- Record both numbers in the completion report, not just the before/after
  delta against oxide1090's own prior run.
- A regression against oxide1090's own baseline follows the 15% threshold in
  `performance-benchmarks`. Falling behind the C reference on a path the
  relevant `PLAN_NN_*.md` stub calls out as benchmarked is a correctness-bar
  miss, not a tolerable regression, and is a stop-and-ask.

## Catalogue

Empty until the first benchmark lands (no crate beyond `xtask` exists yet).
Each task that adds a benchmark adds a row here in the same commit:

| Area | Bench file | Bench IDs | C counterpart |
| ---- | ---------- | --------- | -------------- |
| | | | |

## When to stop and ask

- The area being changed is performance-sensitive but no row covers it and
  no `PLAN_NN_*.md` stub calls it out as benchmarked either. Stop and ask
  whether a benchmark is in scope for this task.
- The C reference cannot be driven with the same input as the Rust side
  (e.g. the comparison surface does not exist yet for the area under test).
  Surface this; do not substitute a same-implementation-only comparison
  silently.
- A benchmarked area falls behind the C reference after a change that was
  not expected to affect it. That is a regression against the compatibility
  bar in `Documents/MASTER_PLAN.md`, not routine noise.
