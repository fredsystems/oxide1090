---
name: oxide1090-extend-or-extract
description: Use ONLY when working in the oxide1090 repository AND about to make something bigger rather than give it a home -- adding a field to a struct so code outside its owner can read it later (across a crate, thread, or wire-format boundary), adding a branch or block to a function that is already very long, adding a parameter to a function that already has many, copying a computation because the real one is unreachable from where you need it, extracting a pure helper solely so a predicate can be unit-tested, or writing a test that re-implements production logic inline to pin it. Also triggers on any too_many_lines / too_many_arguments allow you are about to add or rely on. Gives explicit scope to propose a new module or crate instead of extending in place.
---

# oxide1090: extend in place, or give it a home?

The default failure mode in a growing workspace is "extend in place" by
omission: no skill gives scope to propose anything else, so an agent extends
whatever function or struct is already open. This skill exists to give that
scope explicitly, before it becomes measured technical debt instead of a
hypothetical one.

Architecture invariants that constrain any answer: `oxide1090-architecture`.

**Proposing a new module or crate is in scope. Extending in place because
you had no mandate to do otherwise is not.**

## The trigger, concretely

Stop and consider a new home when any of these is true:

- **You are adding a field to a struct purely so something outside its
  owner can read it later.** Especially across a crate boundary, a thread
  boundary, or a wire-format boundary (Beast, SBS, JSON, binCraft, state).
  That field has no owner. Say so.
- **You are adding a branch or block to a function that is already very
  long**, and your addition has no natural relationship to what the function
  is for -- it is simply the place that happened to have the values in
  scope.
- **You are adding a parameter to a function that already has many**, or
  relying on an existing `#[expect(clippy::too_many_arguments)]` /
  `#[expect(clippy::too_many_lines)]`. Those are a record of a previous
  decision to extend in place, not permission to do it again.
- **You are copying a computation** because the "real" one is unreachable
  from where you need it.
- **You are extracting a pure helper solely so a predicate can be
  unit-tested.** The helper is welcome; the reason you needed it is the
  signal -- the predicate cannot be constructed where it lives.
- **A test has to re-implement production logic inline** to pin it. That
  means the logic has no callable home.

## What to propose

1. **Default to a module, not a crate.** Design it as if it were a crate --
   explicit public surface, nothing reaching into its internals, documented
   invariants -- but land it as a module. Crate boundaries are the
   highest-friction refactor to undo, and in this workspace a new crate also
   means a new row in `agents.md`'s workspace table and a new place in
   `oxide1090-architecture`'s layer tables.
2. **Crate extraction is a separate, final, mechanical step** and requires
   maintainer sign-off. Never create a crate mid-subtask.
3. **Name the invariant the new home enforces.** "This holds the fields a
   differential test needs to observe before the real output channel exists,
   and nothing else" is a design. "A struct to hold some things" is not. If
   you cannot state the invariant, you have not found the boundary yet.
4. **Respect the dependency graph.** `oxide1090-architecture` governs. A new
   home that needs an upward dependency is still forbidden.
5. **Prefer the smallest home that fixes the ownership problem.** A module
   in the crate that already owns the data beats a new crate. A named struct
   beats a module. A better-named existing type beats a new one.

Two neighbouring skills answer the follow-on questions once you have decided
the logic does need a home here: **`oxide1090-module-cohesion`** (which
file -- one concept per module) and **`oxide1090-state-representation`**
(what type the state should be -- a named domain enum, not a bare `bool`).

## Surface it -- do not silently take either option

This is the actual rule, and it cuts both ways:

- **Do not silently extend in place.** That is the failure this skill exists
  to stop.
- **Do not silently create the new home either.** Inventing a module or
  crate mid-subtask is its own scope violation.

Report the choice and let the orchestrator decide. Per
`agent-orchestration-protocol`, a sub-agent that hits one of the triggers
above **stops and reports**; the orchestrator resolves it by re-scoping or
sequencing, not by widening the sub-agent's scope.

## What this does not license

- **Not a mandate to restructure adjacent code you happen to dislike.** The
  proposal must be *caused* by the change you were asked to make.
- **Not a route around the architecture invariants.** See
  `oxide1090-architecture`. A new home does not make an upward dependency
  acceptable.
- **Not a crate per concept.** The planned crate layering in
  `oxide1090-architecture` is already fine-grained; it does not need
  further splitting beyond what that skill's tables describe.
- **Not justified by line count alone.** A long module with one clear
  responsibility is fine. A short function accumulating decisions that
  belong to several layers is not. **Absence of an owner is the
  justification; size is only ever a symptom.**

## When to stop and ask

- You have found a trigger but the right home is genuinely unclear. Stop --
  describe the ownership problem and let the maintainer choose.
- The new home would need a new crate. Stop -- that needs sign-off, always.
- The new home would require an upward dependency. Stop -- that is a hard
  invariant, not a trade-off.
- Fixing the ownership problem properly is much larger than the task you
  were given. Stop and say so, rather than doing a partial version that
  leaves two homes for one concept. A numbered cleanup entry in the host
  task's plan document is the correct output here (see
  `agent-orchestration-protocol`).
