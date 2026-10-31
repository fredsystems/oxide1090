---
name: oxide1090-plan-status-lifecycle
description: Use ONLY when working in the oxide1090 repository AND changing task status in Documents/MASTER_PLAN.md or a PLAN_NN_*.md document -- most importantly when a task's PR merges, when a task is activated, or any time MASTER_PLAN.md is edited. Codifies this repo's status vocabulary (Stub/Planned/In progress/Pending merge/Complete), the task-number-is-execution-order rule, the contiguous-completed-prefix merge barrier, and the two-tables-must-agree invariant between Task Summary and Completion Tracking.
---

# oxide1090: MASTER_PLAN status lifecycle

The generic rules -- merge is the completion trigger, an index and its detail
documents are reconciled in the same commit, numbering is execution order, no
forward dependencies, a number freezes once work starts, and the merge
barrier for concurrent plans -- live in the shared
**`plan-sequencing-discipline`** skill. This skill is oxide1090's concrete
instance of them: the exact tables, the exact status vocabulary, and the
merge-barrier rule as this repo's `Documents/MASTER_PLAN.md` states it.

`Documents/MASTER_PLAN.md` tracks status in **two** hand-maintained tables
that must always agree:

1. The **Task Summary** table, near the top -- the `Status` column.
2. The **Completion Tracking** table, near the bottom -- the `Started` /
   `Completed` / `Notes` columns.

Each `PLAN_NN_*.md` document also carries its own `## Status` line, which
must agree with both.

## The task number is the execution order

oxide1090 has no version concept layered on top of task numbers -- unlike a
repo with a version roadmap, **the task number alone is the schedule**.
Task 01 depends on nothing; every later task's `Dependencies` column names
only lower numbers. `Documents/MASTER_PLAN.md`'s own "Branch and Workflow
Rules" section states this: "The task number **is** the execution order.
Dependencies always point at lower numbers."

## The status values and their transitions

Status moves in one direction only:

`Stub` -> `Planned` -> `In progress` -> `Pending merge` -> `Complete`

- **`Stub`** -- an enriched stub per `plan-decomposition`: goal, durable
  decisions, scope summary, "decide at activation" list, C reference
  sources -- but no per-subtask breakdown.
- **`Planned`** -- activated: the plan document now carries a full
  per-subtask breakdown written against the current codebase, work has not
  started.
- **`In progress`** -- a `task-NN/short-description` branch exists and work
  is underway.
- **`Pending merge`** -- every subtask is done, `cargo xtask ci` is green on
  the branch, PR open but not yet merged.
- **`Complete`** -- **the defining event is the merge**, not the last
  subtask commit. Advance to `Complete` the moment the PR merges into
  `main`.

## The merge barrier: a contiguous completed prefix

A task may merge only when **every lower-numbered task is already
`Complete`**. `Documents/MASTER_PLAN.md` states this directly: "A task may
merge only when every lower-numbered task is `Complete`." Tasks 02 and 03
are the one documented exception to *concurrent work* (they depend only on
01 and touch disjoint crates), and even there the merge order is fixed:
"merging 02 before 03."

This is weaker than strict serial *execution* -- adjacent incomplete tasks
may be worked on concurrently -- but it is a hard barrier on *completion*.
Letting Task 05 merge while Task 03 sits at `Planned` breaks the prefix
even if nobody is actively blocked on it.

## The merge-time rule (the one that gets forgotten)

**When a task's PR merges, in the SAME change that records the merge you
MUST:**

1. Flip that task's `Status` in the Task Summary table to `Complete`.
2. Flip the `## Status` line in the task's own `PLAN_NN_*.md` to `Complete`.
3. Fill in / confirm the task's `Completed` date and `Notes` in the
   Completion Tracking table.

Do not leave a task at `Pending merge` after its PR has merged. Do not mark
a task `Complete` in one place while another still says `Planned` /
`Pending merge`.

## Consistency check (run on every `MASTER_PLAN.md` edit)

1. Every task with a `Completed` date in the Completion Tracking table reads
   `Complete` in the Task Summary table, and vice versa.
2. No `Pending merge` string survives for a task whose PR has merged.
3. The task's own `PLAN_NN_*.md` `## Status` line agrees with both tables.
4. No task reads `Complete` while a lower-numbered task does not.

## Hard rules

- Status is one-directional. A task never moves backward without an
  explicit maintainer decision recorded in the Notes.
- The two `MASTER_PLAN.md` tables, and the task's own plan document, must
  always agree. If you touch one, reconcile the others in the same change.
- The merge is the `Complete` trigger -- not the last commit on the branch,
  not the PR being opened.
- No informal "done-ish" states. A task is exactly one of the five status
  values.
- Only the next task to execute carries a per-subtask breakdown. Do not
  write a breakdown into a `Stub` task's document ahead of its activation --
  that is a `plan-decomposition` violation, not a status one, but it shows
  up here as a document that claims `Planned` status it has not earned.

## When to stop and ask

- A task's PR merged but the branch history is ambiguous about whether it
  merged at all, or into an unexpected target. Confirm with the maintainer
  before flipping status.
- You find pre-existing drift (a `Pending merge` task that clearly merged
  long ago). Reconcile it -- but if reconciling reveals a task that was
  reverted or partially landed, stop and ask rather than guessing its true
  status.
- A task would merge while a lower-numbered task is not `Complete`. That is
  the merge barrier; do not merge out of order to unblock yourself.
