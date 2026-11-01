# C oracle harness

Test-only C programs that expose behaviour of the C readsb reference (pinned at the parity
commit) that its own binary does not show. Rust differential tests run them as the oracle and
byte-compare their output against oxide1090's. Nothing here is shipped, and no test-only flag is
added to either `readsb` binary.

## Building

The programs are the flake package `readsb-harness`:

```sh
nix build .#readsb-harness
```

`harness/Makefile` copies the `readsb-src` flake input to a writable directory and runs readsb's
own Makefile there with the overrides `readsb-reference` uses, so the objects carry the reference's
exact compiler flags. It then reads readsb's final `CFLAGS` back out, archives every object except
`readsb.o`, `sdr_ifile.o`, and `sdr_beast.o` into `libreadsb.a`, and compiles each `harness/*.c`
with those flags (plus `-Wno-return-type`) against the archive. Each program is installed as
`bin/<name>`.

The dev shells export `OXIDE1090_READSB_HARNESS`, the directory holding the programs. `.envrc`
watches `harness/*`, so direnv rebuilds the package when a harness file changes.

## Programs

### config_dump

Runs readsb's real `configSetDefaults`, `parseCommandLine`, and `configAfterParse` (file-static
functions, reached by a unity build of the unmodified `readsb.c`, `sdr_ifile.c`, and
`sdr_beast.c`) and prints the resulting configuration. Invoke it with readsb's command-line
arguments.

- Exit status and stderr are readsb's own. A parse error still calls `exit()` inside readsb and
  nothing is dumped; so does `configAfterParse` when no network or SDR input is selected (add
  `--net` to see a dump).
- `HARNESS_STAGE` selects where to stop and dump: `defaults` (after `configSetDefaults`), `parse`
  (after `parseCommandLine`), or unset / anything else (after `configAfterParse`).
- stdout is one `name=value` line per field, in this order: the members of `struct _Modes` listed
  in `config_fields.inc` (declaration order), then `ifile.*`, then `BeastSettings.*`.
- Value formats:
  - integers: decimal;
  - `double` and `float` (promoted to `double`): `%a` hex float;
  - `char *`: `"..."` with bytes 0x20-0x7e literal except `"` and `\`, every other byte as
    `\xHH` (lowercase hex), or `(null)`;
  - `uuid`: all 48 bytes as 96 lowercase hex digits.
- Connectors are printed where `net_connectors` sits in the struct: `net_connectors_count=N`,
  then for each connector `net_connectors[i].<member>=` for `connect_string`, `address`,
  `address0`, `address1`, `port`, `port0`, `port1`, `protocol`, `uuid` (strings) and
  `silent_fail` (integer). `connect_string` reads as the first token because readsb tokenizes it
  in place.
- `config_fields.inc` is hand-maintained: one entry per configuration field, with a comment
  block listing the excluded runtime-only members.

### cparse_oracle

Evaluates the C library's number parsers (in the C locale, since readsb never calls `setlocale`).
Reads requests from stdin, one per line, and writes exactly one response line per request:

```text
<func> <base> <input-hex>
```

- `func` is one of `strtol`, `strtoll`, `strtoul`, `strtod`, `atoi`, `atof`.
- `base` is a decimal integer and is always present. `strtod`, `atoi`, and `atof` ignore it;
  the other functions pass it through unchanged, so an invalid base reports `EINVAL`.
- `input-hex` is the input bytes as hex (either case; may be empty for an empty string). The
  decoded input must not contain a NUL byte.
- `errno` is zeroed before each call.

Responses (value, bytes consumed, `errno`; `%a` is a hex float):

| func                | response format                      |
| ------------------- | ------------------------------------ |
| `strtol`, `strtoll` | `%ld %td %d` (`%lld` for `strtoll`)  |
| `strtoul`           | `%lu %td %d`                         |
| `strtod`            | `%a %td %d`                          |
| `atoi`              | `%d`                                 |
| `atof`              | `%a`                                 |

A malformed request (unknown `func`, a `base` that is not a decimal integer, odd-length or
non-hex `input-hex`, a decoded NUL byte, or extra fields) is answered with the single line
`error`.

## Adding a program

Drop a `.c` file in this directory. The Makefile compiles every `harness/*.c`, so neither it nor
`flake.nix` changes. A new file must be visible to git before nix can see it: run
`git add --intent-to-add harness/<name>.c`. To reach readsb's static functions, unity-build the
`.c` files as `config_dump.c` does; to use only its public functions, link against
`libreadsb.a` with a plain `#include "readsb.h"`. Document the program's I/O contract here.
