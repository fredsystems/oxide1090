---
name: oxide1090-task-activation
description: Use ONLY when working in the oxide1090 repository AND activating the next task from Documents/MASTER_PLAN.md -- turning a Stub PLAN_NN_*.md document into a per-subtask breakdown, or decomposing any task's subtasks against the code that exists at activation time. Names the oxide1090-specific reading list (MASTER_PLAN, the task stub, oxide1090-architecture, the C reference sources the task ports) and the decomposition heuristics peculiar to this repo (audit before implement, types before behaviour before output, differential-test and bench-capture subtasks, compat-docs once they exist).
---

# oxide1090: task activation specifics

The generic policy -- two-tier plans, just-in-time decomposition, the
orchestrator/implementer division of labour, the five-part subtask contract
and its template, and the "no unresolved design decision reaches the
implementer" rule -- lives in **`plan-decomposition`**. Read that first.
This skill only carries what is specific to oxide1090.

## Activation recon: what to read in this repo

Before decomposing anything, read the following, in order:

1. **`Documents/MASTER_PLAN.md`** -- the task's row in the Task Summary
   table, its `Dependencies` column, and the relevant entries in "Dependency
   Details" and "Durable Decisions". Confirm every lower-numbered task is
   `Complete` before activating (`oxide1090-plan-status-lifecycle`'s merge
   barrier).
2. **The task's own `PLAN_NN_*.md` stub** -- Goal, Durable Decisions, Scope
   Summary, "Decide at Activation" (this is the activation conversation's
   agenda -- do not silently pick answers), and C Reference Sources.
3. **The `oxide1090-architecture` skill** -- the crate layer the task's work
   lands in, and the dependency direction it must not violate. If the task
   adds a crate not yet in that skill's tables, the activation breakdown
   must include updating it.
4. **The C reference source files** the task's stub lists under "C
   Reference Sources", read at the parity commit
   (`6a8287d7ad275fd3663918c74e6a7c2765b06a7e`, built by the flake's
   `readsb-reference` package). Do not decompose a port from memory of what
   a function does -- read it. This is the same rule `agents.md`'s "When to
   Stop" section states for implementation; it applies equally at
   decomposition time.

## oxide1090 decomposition heuristics

These are the seams this codebase actually splits along:

- **Audit before implement.** When the C reference's behaviour for a seam
  is ambiguous, under-documented, or a "Decide at Activation" item has no
  obvious answer from reading the source alone, the first subtask is a
  READ-ONLY audit of the C reference whose findings feed the implementation
  subtasks. Do not fold the audit into the first implementation subtask.
- **Types before behaviour before output.** A typical port splits: (a) the
  typed representation (a decode message struct, a config field, a tracking
  state), in the foundation or decode crate that owns it; (b) the
  behaviour that produces or consumes it; (c) the wire or file encoding
  that makes it externally observable. Each is its own subtask, in that
  order. Because foundations sit at the bottom of
  `oxide1090-architecture`'s layer graph, (a) is also the natural
  foundation-first subtask when a task runs as parallel workstreams -- see
  `parallel-work-isolation`.
- **Every ported behaviour gets a differential-test subtask against the C
  reference.** Porting a decode routine, a protocol encoder, a tracking
  rule, or an output format without a subtask that proves byte-exact (or,
  for compressed formats, decompressed-byte-exact) parity against the C
  reference on the same input is incomplete per
  `Documents/MASTER_PLAN.md`'s compatibility bar. The subtask names which
  `oxide1090-difftest` capability it uses or extends.
- **Hot paths get a bench-capture subtask versus C.** If the ported code
  lands in an area `oxide1090-bench-table` already covers, or is clearly
  performance-sensitive (decode, signal conversion, JSON/binCraft
  rendering, network framing), the breakdown includes a subtask that adds
  or runs the relevant benchmark against the C reference binary on
  identical input, per `performance-benchmarks` and `oxide1090-bench-table`.
- **Compat-docs subtask once `COMPAT_COVERAGE.md` / `COMPAT_GAPS.md`
  exist** (created by Task 02). Any task from Task 03 onward that changes
  option coverage, protocol coverage, or output coverage gets a subtask
  that updates those documents, never a hopeful mention folded into an
  implementation subtask.
- **Cross-cutting checklists get their own subtask**, same as the generic
  rule: a new crate needs a workspace `members` entry, an `agents.md`
  workspace-table row, and (per `oxide1090-architecture`) a layer-table
  entry -- all three, every time, as one subtask if several crates land
  together.

## Verification in every subtask

Every implementation subtask names `cargo xtask ci` (the full sequence:
`lint`, `deny`, `machete`, `build`, `test`, `bench-compile`,
`check-default`, `test-default`) and leaves it green, plus any
subtask-specific differential-test or benchmark command named above.

## Status, once activated

Set the task to `Planned` as part of writing the breakdown. Every
subsequent transition -- including the one that gets forgotten, advancing to
`Complete` when the PR merges -- is governed by
**`oxide1090-plan-status-lifecycle`** for this repo's vocabulary and
two-table invariant, and by **`plan-sequencing-discipline`** for the generic
rules (merge is the completion trigger, the merge barrier, no forward
dependencies).

## When to stop and ask

The generic stop conditions are in `plan-decomposition`. oxide1090
additions:

- A "Decide at Activation" item has no answer obvious from the C reference
  source. That is the activation conversation with the maintainer; do not
  guess Mode S / ADS-B semantics or readsb behaviour.
- The task would require a crate dependency that `oxide1090-architecture`
  forbids (upward, or a second C library link). That is an architecture
  decision, not a decomposition one -- surface it before writing subtasks
  that assume it away.
- The C reference source the task depends on is itself ambiguous or
  contradicts `Documents/MASTER_PLAN.md`'s compatibility bar (e.g. a
  behaviour that looks unintentional in the C reference). Do not decompose
  around a guess; flag it.
- Decomposition would require a new differential-test capability
  `oxide1090-difftest` does not yet have. Note it as a dependency of the
  relevant subtask rather than silently deferring the parity check.
