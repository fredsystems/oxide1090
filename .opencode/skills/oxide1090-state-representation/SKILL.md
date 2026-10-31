---
name: oxide1090-state-representation
description: Use ONLY when working in the oxide1090 repository AND about to add a bool field or bool parameter, pass a bare true/false, or reach for an excessive_bools allow. Carries the wire/state-format stop condition specific to this repo -- converting a bool must not change any byte of Beast, SBS, JSON, binCraft, or persistent-state output -- plus the boilerplate-is-accepted decision. The generic bool-to-enum rules live in the shared state-representation skill.
---

# oxide1090: state is a named enum

The generic rules -- name the enum for its domain, the three cases where a
bool MUST become an enum (parameters, mutually-exclusive pairs, values
crossing a boundary), the three cases where a bool is correct (independent
simultaneous signals, modifier sets, external-format toggles) -- live in the
shared **`state-representation`** skill. Read that first. This skill carries
only the oxide1090-specific parts.

## The compatibility bar overrides convenience, in both directions

oxide1090's defining constraint is **byte-exact compatibility with the C
reference**. That constraint cuts both ways for this skill:

- **Converting a bool to an enum must not change a single byte of wire or
  file output.** Beast, SBS, raw/AVR, JSON, binCraft, and persistent-state
  (`blob_XX.zstl`) output are compatibility surfaces. If a C `bool`-shaped
  field (a packed struct bit, a JSON `true`/`false`, a Beast flag byte) is
  represented as a Rust enum internally, the serialisation boundary must
  still emit exactly what the C reference emits. The enum is an internal
  readability improvement; it is invisible on the wire.
- **A C bitfield or packed-struct bool stays a bool at the layout
  boundary.** `oxide1090-bincraft` and `oxide1090-state` reproduce GCC
  struct layouts byte-for-byte (see the layouts captured under
  `Documents/reference/c_layouts/` from spike 01.14). A field that is a
  single bit in that layout is read and written as a bit there; convert to a
  domain enum only *after* decoding, the same way a config toggle
  deserialised from TOML stays a bool at the parse boundary per the shared
  skill's config-toggle case.

## Internal state still gets the enum

Everywhere that is not a wire or file format -- tracking state machines,
decode-path flags, connection lifecycle, CLI option parsing results -- the
generic rule applies at full strength. A `bool` crossing a crate boundary
(e.g. between `oxide1090-net` and `oxide1090-track`), a thread boundary, or
a function's parameter list needs a named domain enum exactly as the shared
skill describes. The compatibility exception above is narrow: it protects
the serialised bytes, not the Rust types that produce them.

## Boilerplate is accepted

The cost of an enum here is boilerplate (`Display`, `FromStr`, manual
`Debug` where derived output would differ from the C reference's wording).
Boilerplate and extra lines of code are accepted in exchange for
readability and for the ability to make an illegal internal state
unrepresentable. Do not cite verbosity or line count as a reason to keep a
bool for internal state.

## Where the new enum should live

A separate question: `oxide1090-module-cohesion` (which file) and
`oxide1090-extend-or-extract` (does it belong here at all, or does the
enum's existence imply the surrounding function has outgrown its home).

## When to stop and ask

- Converting a bool would change a byte of Beast, SBS, raw/AVR, JSON,
  binCraft, or persistent-state output. Stop; that is a compatibility
  question per `Documents/MASTER_PLAN.md`'s "byte-exact compatibility is
  correctness" rule, not a style one.
- The bool mirrors a GCC bitfield or packed-struct layout and the right
  boundary for converting it to an enum is unclear. Stop and confirm where
  the layout boundary actually sits before converting on either side of it.
- The right enum spans a crate boundary and would need a new type in a
  foundations crate. Fine in principle, but say so -- per
  `oxide1090-architecture` it affects every downstream crate.
- You are tempted to introduce one generic two-state enum to fix several
  unrelated bools at once. Don't. One enum per concept.
