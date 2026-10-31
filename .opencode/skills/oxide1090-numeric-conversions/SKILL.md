---
name: oxide1090-numeric-conversions
description: Use ONLY when working in the oxide1090 repository AND writing or reviewing Rust code that converts between numeric types (usize, u32, i32, f32, f64, etc.). Codifies the as_conversions-denied-outright rule and mandates the in-house oxide1090-conv crate's ValueFrom/ValueInto/ApproxFrom/ApproxInto/ConvUtil API.
---

# oxide1090: numeric conversions go through `oxide1090-conv`

`as_conversions` is **denied outright** in `[workspace.lints.clippy]`
(`as_conversions = "deny"`, no per-crate override). There is exactly one
sanctioned `as`-cast site in the entire workspace, described below. Every
other numeric conversion goes through the in-house `oxide1090-conv` crate
(Task 01.7), which replaces `conv2`.

## Why in-house instead of `conv2`

`Documents/MASTER_PLAN.md`'s dependency policy minimises external crates:
where only a slice of a crate would be used, write an in-house stand-in.
`oxide1090-conv` is the first instance of that rule, and it exists
specifically so the rounding semantics match the C reference exactly --
`conv2`'s rounding schemes were never written against `round()` /
`nearbyint()` parity, which oxide1090 needs for byte-exact output.

## The API

- **`ValueFrom<Src>` / `ValueInto<Dst>`** (blanket impls): checked,
  lossless-or-error conversion between primitive integer types, and integer
  -> float only where the conversion is exact (`u8`/`u16`/`u32`/`i8`/`i16`/
  `i32` -> `f64`; `u8`/`u16`/`i8`/`i16` -> `f32`). Integer-to-integer pairs
  delegate to `TryFrom`; returns `Result<Dst, ConvError>`.
- **`ApproxFrom<Src, Scheme>` / `ApproxInto<Dst, Scheme>`**: float -> integer
  and wide-integer -> float, where the conversion is inherently lossy and a
  rounding scheme must be named. Schemes are zero-sized types:
  - `RoundToNearest` -- ties away from zero, matching C `round()`.
  - `RoundToNearestEven` -- matching C `nearbyint()` / `rint()` in the
    default rounding mode.
  - `RoundToZero` -- matching a C cast's truncation.
  - `RoundDown` -- `floor`.
  - `RoundUp` -- `ceil`.

  Float -> integer conversions check NaN and range **after** rounding, not
  before -- a value that rounds into range must succeed even if the
  unrounded value was technically out of range, and a value that is NaN or
  rounds outside the target's range returns `ConvError::NotANumber` or the
  appropriate overflow variant.
- **`ConvUtil`** extension trait for inline chaining: `value_as::<T>()`,
  `approx_as::<T>()` (defaults to `RoundToNearest`), `approx_as_by::<T,
  S>()` for an explicit scheme.
- **`ConvError`**: `{ NegOverflow, PosOverflow, NotANumber }`, hand-written
  `Display` and `std::error::Error` (no `thiserror`, per the workspace's
  error-type policy). `#[must_use]` on every fallible conversion;
  `#[inline]` on every conversion function -- these run on decode and
  formatting hot paths.

## When `From` / `Into` is correct instead

Use plain `From` / `Into`, not `oxide1090-conv`, for conversions the **type
system itself** guarantees are lossless on every target this workspace
supports (Linux x86_64 and aarch64 -- see `Documents/MASTER_PLAN.md`):
`u8 -> u16`, `u8 -> u32`, `u16 -> u32`, `i8 -> i16`, `i8 -> i32`, and their
widening-to-`u64`/`i64`/`usize`/`isize` equivalents where the target is
provably at least as wide on every supported platform. The standard
library already provides these as infallible `From` impls; reach for
`oxide1090-conv` only where the standard library does not offer `From`,
i.e. where the conversion can fail or is approximate.

**`usize -> u32` is NOT one of these**, even when the values in hand are
known to be small. `usize` is 64-bit on every target this workspace
supports today, but the type system does not know that the value is
small -- only the call site does, informally. Route it through
`oxide1090-conv`'s `ValueFrom` / `value_as`, which fails explicitly instead
of silently wrapping if the assumption is ever wrong.

## When `as` is still OK

- **Exactly one site in the workspace**: `oxide1090-conv`'s private float
  module, which implements the checked/approximate paths above. It carries
  a module-level `#![expect(clippy::as_conversions,
  clippy::cast_possible_truncation, clippy::cast_sign_loss,
  clippy::cast_possible_wrap, clippy::cast_precision_loss, reason =
  "range-checked above; this module is the workspace's only sanctioned
  as-cast site")]`. No other module, in any crate, may add a matching
  `#[expect]` -- a second site is a sign the conversion belongs in
  `oxide1090-conv` instead of being re-implemented locally.
- **Test code** (`#[cfg(test)]` modules and files under `tests/`), per
  `clippy.toml`'s `allow-*-in-tests` settings.
- **Benchmark code.**

## Examples

```rust
// Wrong (production):
let bytes_written = (count as i32) - (skipped as i32);

// Right (production):
use oxide1090_conv::ValueInto;
let bytes_written: i32 = count.value_into()? - skipped.value_into()?;
```

```rust
// Wrong (production):
let scaled = (altitude_ft as f64) * FEET_TO_METERS;

// Right (production):
use oxide1090_conv::{ApproxInto, RoundToNearest};
let altitude_m: f64 = ApproxInto::<f64, RoundToNearest>::approx_into(altitude_ft)?
    * FEET_TO_METERS;
// Or with ConvUtil, when RoundToNearest is the right default:
use oxide1090_conv::ConvUtil;
let altitude_m: f64 = altitude_ft.approx_as::<f64>()? * FEET_TO_METERS;
```

## Handling the failure case

Handle a conversion failure explicitly. `.unwrap()` / `.expect()` in
production code is both a panic (see `rust-best-practices`) and a way to
silently discard a structured error. Wrap the conversion in the calling
crate's own typed error:

```rust
let row_idx: i32 = raw_index
    .value_into()
    .map_err(|_| DecodeError::IndexOverflow(raw_index))?;
```

## Hot-path benchmark stop condition

Decode, signal, and formatting code runs on the hot path that must stay as
fast as or faster than the C reference (see `oxide1090-bench-table`). If a
checked `oxide1090-conv` conversion benchmarks measurably slower than the
`as`-cast it replaces on a benchmarked path, **do not bypass the lint**.
Surface the benchmark numbers per `performance-benchmarks` and
`oxide1090-bench-table`. The usual structural fix is to narrow the value's
type earlier (so the conversion becomes one of the lossless `From` cases
above) rather than to re-introduce an unchecked cast.

## Related concern: field extraction from Mode S frames

Extracting a bit-field from a 7- or 14-byte Mode S frame (`getbits()` /
`getbit()` in the C reference) is a **bit-extraction** operation, owned by
`oxide1090-bits` (Task 03), not a numeric-conversion one. `oxide1090-bits`
itself uses `oxide1090-conv` internally wherever it narrows a shift result
to a smaller integer type. Code calling into `oxide1090-bits` should not
need its own `as`-cast or `oxide1090-conv` call to get a field value into
the right type -- if it does, that is usually a sign the bit-extraction
function should return the narrower type directly.

## Why this matters

`Documents/MASTER_PLAN.md`'s correctness bar is **byte-exact compatibility
with the C reference**. A silent truncation or an off-by-one rounding mode
does not just cause a logic bug here -- it produces output that diverges
from the C reference by one byte, which is precisely what the differential
test harness (`oxide1090-difftest`) exists to catch. `oxide1090-conv`
turns that class of bug into a compile-time obligation or a structured
runtime error, both fixable; a silent `as` cast is neither.

## When to stop and ask

- A genuinely lossless `as` cast is being flagged, but it does not fit the
  `From` cases above. Check whether the source type is wider than the
  destination on either supported target (x86_64 or aarch64) before
  assuming it is safe -- `usize -> u32` already fails this check on both.
  If it is genuinely safe and no `From` impl exists, that is a gap in
  `oxide1090-conv`'s coverage; extend it rather than adding a second
  `#[expect]` site.
- A hot-path loop benchmarks measurably slower with `oxide1090-conv` than
  with `as`. Don't bypass; surface the benchmark per
  `oxide1090-bench-table`. There is usually a structural fix.
- The failure case of a `value_into()` call is genuinely unreachable.
  Restructure so that is expressed via the type system (narrow the source
  type at construction) rather than by `.unwrap()`.
- A conversion needed by decode, signal, or state code does not fit any
  case `oxide1090-conv` currently covers (e.g. a new rounding scheme, or a
  wider integer pair than Task 01.7 implemented). Stop and propose the
  extension; do not add a local `as`-cast workaround.
