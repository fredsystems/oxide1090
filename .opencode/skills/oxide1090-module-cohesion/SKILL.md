---
name: oxide1090-module-cohesion
description: Use ONLY when working in the oxide1090 repository AND deciding which file a new type, struct, enum, or trait belongs in. Carries the oxide1090-specific boundary table with neighbouring skills (extend-or-extract, state-representation, architecture); the exemplar is filled in once the first crate with a multi-module layout exists. The generic one-concept-per-module rules live in the shared module-cohesion skill.
---

# oxide1090: which file does this type go in

The generic rules -- one **concept** per module (not one type per file), the
path names the concept, length is a symptom not the rule, never widen
visibility to enable a split, no `utils`/`helpers` module -- live in the
shared **`module-cohesion`** skill. Read that first. This skill carries only
the oxide1090-specific parts.

## The exemplar

Not yet established. Only `xtask` exists today, and its dispatch table lives
in one module by design (Task 01.3's `report.rs` carries the print exception,
`main.rs` the dispatch). The first crate with a genuinely multi-concept
layout -- expected to be `oxide1090-modes` or `oxide1090-net` once Tasks 03
and 05 land -- becomes this skill's exemplar. The task that establishes it
updates this section in the same commit, rather than leaving this skill
pointing at nothing.

## The mechanical check

Does your type's name relate to any segment of the file path? Use the same
check the shared skill describes: a reader should predict a file's contents
from its path alone. A type parked in whatever file the caller happened to
be editing, or a cache parked in the module that happened to need it, is the
failure pattern to watch for -- concretely, in this codebase that looks like
a `ConvError` variant added to `oxide1090-tz`'s module because the timezone
code needed one, instead of extending `oxide1090-conv`'s own error type.

## Boundary with the neighbouring skills

Four different questions, asked in this order:

| Question | Skill |
| -------- | ----- |
| Does this logic belong here at all? | `oxide1090-extend-or-extract` |
| Which file, given that it does? | this skill + `module-cohesion` |
| What type should the state be? | `oxide1090-state-representation` |
| Which crate, and which direction? | `oxide1090-architecture` |

## When to stop and ask

- The right home is a new directory that reorganises an existing module
  tree. Stop -- that is a structural change, not a placement decision.
- The type is genuinely shared by two concepts and has no natural owner.
  That usually means the concept boundary is wrong, which is an
  `oxide1090-extend-or-extract` question.
- Placing the type correctly would require making it `pub` across a crate
  boundary. Stop -- see `oxide1090-architecture`.
- You believe an existing file needs splitting to do your task properly.
  Stop and report it. Per `agent-orchestration-protocol` that is a numbered
  cleanup entry for the orchestrator to schedule, not something to fold into
  the current change.
