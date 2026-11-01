---
name: oxide1090-wire-compat-docs
description: Use ONLY when working in the oxide1090 repository AND changing option, protocol, or output coverage, adding an intentional difference from C readsb (including a reproduced piece of C undefined behaviour), or closing one. Keeps Documents/COMPAT_COVERAGE.md and Documents/COMPAT_GAPS.md in sync with the code in the same commit, and defines the Not started / Parsed / Implemented / Verified status vocabulary, the rule that Verified needs a named differential test, and the never-delete, never-reuse rules for GAP-NNN entries.
---

# oxide1090: the COMPAT documents

oxide1090 is a drop-in replacement for readsb (`Documents/MASTER_PLAN.md`, "Compatibility bar"). Two
documents record how close it is, and they are only worth anything if they are updated in the same
change as the code.

- **`Documents/COMPAT_COVERAGE.md`** -- what is covered. Three tables: **Options** (every named row of
  the option table, plus `--help`, `--usage`, `--version`, `-V`, `-?`, `--structs`, and the viewadsb
  personality), **Protocols** (every `--net-connector` protocol and every port option), and
  **Outputs** (every file and stream readsb writes). Each row has a status and an owning task.
- **`Documents/COMPAT_GAPS.md`** -- what differs. Numbered `GAP-NNN` entries for each intentional or
  known difference from C, and one table, "Reproduced C undefined behaviour", with a row for every
  site where oxide1090 copies behaviour the C build leaves undefined or implementation-defined. That
  table is the single place the maintainer reviews the copy-versus-fix decision.

## The status vocabulary

| Status        | Meaning                                                                                                        |
| ------------- | -------------------------------------------------------------------------------------------------------------- |
| `Not started` | Nothing exists.                                                                                                |
| `Parsed`      | Accepted with C-identical parse-time semantics and messages; the effect on the runtime is not yet implemented. |
| `Implemented` | The runtime behaviour exists.                                                                                  |
| `Verified`    | A named differential test proves byte-exact parity for that row's surface. The Evidence column names the test. |

Status moves forward only. `Parsed` and `Implemented` are claims; `Verified` is a proof, and the proof
is a differential test against the C reference (`oxide1090-difftest`), not a unit test, not a code
read, and not a test that passed only because a tolerance was loosened.

## The checklist

Walk this before every commit that touches option handling, a protocol, an output, or a deliberate
departure from C.

1. **Coverage changes update `COMPAT_COVERAGE.md` in the same commit.** Any change to an option's,
   protocol's, or output's status, owner, or evidence updates its row. A new option row, protocol,
   or output file adds a row. Do not leave the update for a bookkeeping commit.
2. **Every intentional difference is recorded before the commit lands.** A difference from C that
   is chosen -- a different message, an exit where C crashes, a reordered output, a normaliser a
   test needs -- gets a `GAP-NNN` entry with the behaviour (C against oxide1090), why, owning task
   (or `permanent`), evidence, and status. A reproduced piece of C undefined behaviour gets a row in
   the "Reproduced C undefined behaviour" table: option, C `file:line`, what C leaves undefined, the
   x86_64 result, the aarch64 result, and what a fix would look like. New decode, track, or output
   code that copies an undefined C result adds its rows to that same table.
3. **`Verified` requires a named differential test.** Write the test's name in the Evidence column
   (`<test file>::<test>`, or `difftest_cli::<module>::<test>` for the binary's tests). If no
   differential test covers the row's whole surface, the row is `Parsed` or `Implemented`, whichever
   is true.
4. **A closed gap is marked `Closed`, with the commit, and never deleted. IDs are never reused.**
   The next new gap takes the next unused number, even when earlier entries are closed. The same
   goes for a row in the undefined-behaviour table that a fix retires: mark it closed with the
   commit and, if the behaviour now differs from C on purpose, add a `GAP-NNN` for it.
5. **Every task from 03 on carries a compat-docs subtask.** `oxide1090-task-activation` requires a
   subtask of its own, never a mention folded into an implementation subtask, for any task that
   changes option, protocol, or output coverage. It updates both documents for what the task
   changed: statuses, owners, evidence, new gaps, and new undefined-behaviour rows. Task 03 appends
   its decode-side rows.
6. **Use the vocabulary exactly.** The four statuses above, in that spelling, and nothing else: no
   `Partial`, no `Done`, no `WIP`. An owning task is a `MASTER_PLAN.md` task number, or `Backlog`.

Other rules for the two documents:

- Plain text in table cells, no emoji, no `|` inside a cell. Follow `markdown-lint-discipline`:
  every column padded to the widest cell, a blank line above and below each table.
- Keep the Options table's row set equal to the option table in `crates/oxide1090-cli/src/table.rs`.
  When a task adds options (an SDR backend's rows, for example), add them to both in one commit.
- Do not create other documents to explain a status (`no-summary-documents`). A difference is a
  `GAP-NNN` entry, and a status lives in a table row.

## When to stop and ask

- You find a difference from C that you cannot justify from `MASTER_PLAN.md`'s compatibility bar.
  Do not write a gap entry to make it acceptable. The maintainer decides whether it is a bug or a
  recorded gap.
- A differential test passes only with a tolerance, a new normaliser, or a skipped case. That is
  not `Verified`, and it is not a gap until the maintainer says so.
- You are unsure whether a difference is observable (on stdout, stderr, the exit status, a file, or
  the wire). Say so and ask; do not guess at either a gap entry or its absence.
- A row's owning task is unclear from `MASTER_PLAN.md` and the task's plan document. Mark it
  `Backlog` only when the maintainer has said it is unscheduled.
