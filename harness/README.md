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

### decode_dump

Runs readsb's real `scoreModesMessage`, `decodeModesMessage`, and `decodeModeAMessage` from
`libreadsb.a` over frames read from stdin and prints every leaf field of `struct modesMessage`.
The decoder is a pure function of the frame bytes, the per-frame metadata, a small configuration,
the CRC tables, and the ICAO filter, so input is an ordered sequence of directives and frames.

Input is one item per line; everything from a `#` to the end of the line is a comment, and blank
lines are ignored. Hex digits may be either case.

- Directives (`!name arg`):
  - `!nfix <0|1|2>`: CRC error-correction level (`Modes.nfix_crc`), default 1. Only valid before the
    first frame; the CRC tables are built just before the first frame with the value in force (0 and
    1 are cheap, 2 takes about 0.17 s and prints readsb's "Preparing error correction tables" line
    on stderr).
  - `!fixdf <0|1>`: `Modes.fixDF`, default 1.
  - `!decode_all <0|1>`: `Modes.decode_all`, default 0.
  - `!verbatim <0|1>`: `Modes.net_verbatim`, default 0.
  - `!ingest <0|1>`: `Modes.netIngest`, default 0.
  - `!garbage <0|1>`: whether `Modes.garbage_ports` is non-NULL, default 0.
  - `!remote <0|1>`: `mm->remote` for the following frames, default 0.
  - `!timestamp <u64>`: `mm->timestamp` for the following frames, default 0. Decimal, or hex with a
    `0x` prefix.
  - `!icao <hex>`: `icaoFilterAdd`.
  - `!expire`: `icaoFilterExpire`.
- A frame is hex of 2 bytes (Mode A/C, decoded with `decodeModeAMessage` from the 16-bit value), 7
  bytes, or 14 bytes. For 7 and 14 bytes the harness zeroes a `struct modesMessage`, copies the
  bytes zero-padded to 14 into `msg`, sets `msgbits` (56 or 112), `remote`, and `timestamp`, scores
  the bytes with `scoreModesMessage(msg, msgbits)`, then runs `decodeModesMessage`. The setup
  mirrors the Beast network-input path (`decodeBinMessage`); `sysTimestamp`, `signalLevel`, and
  `receiverId` stay 0.
- At start-up the ICAO filter is initialised as `modesInit` does (`icaoFilterInit`, `modeACInit`,
  `icaoFilterAdd(BADDR)`).
- A malformed line (unknown directive, bad argument, `!nfix` after the first frame, a frame that is
  not valid hex of 2, 7, or 14 bytes) prints `error <line>` and processing continues.

Output is one block per frame, ended by a blank line:

```text
frame <lowercase hex>
score <n>
result <n>
<name>=<value>   (one line per field)
cpr_filtered=<n>

```

- A Mode A/C frame prints a bare `modeac` line in place of `score` and `result`.
- Fields follow `struct modesMessage` declaration order; nested structs are `gs.v0`,
  `accuracy.nac_p`, `opstatus.version`, `nav.heading`, and so on. The pointer members (`client`,
  `aircraft`, `messageBuffer`) are not printed.
- Value formats:
  - integers, `bool`s, enums, and bit-fields: decimal;
  - `float` and `double`: `%a` hex float;
  - `msg`, `verbatim`, `MB`, `MD`, `ME`, `MV`: all bytes as lowercase hex;
  - `callsign`: `"..."` of the bytes up to the first NUL, at most 8, bytes 0x20-0x7e literal except
    `"` and `\`, every other byte as `\xHH` (C leaves `callsign[9..15]` uninitialised, so they are
    never printed).
- `cpr_filtered` is `Modes.stats_current.cpr_filtered`, cumulative across the run.
- `score` is the value `scoreModesMessage` returned; the `score=` field is `mm->score`, which only
  the demodulator sets, so it stays 0 here.
- A `_Static_assert` on `sizeof(struct modesMessage) == 600` fails the build if a parity bump changes
  the struct.

### crc_dump

Prints readsb's CRC tables for `nfix` 1 and then 2, reached by a unity include of `crc.c` (the
tables are file-static). Takes no input; the two-bit table makes it take about 0.17 s.

Each mode is a block headed `# nfix <n>` with four sections, each headed by a `#` line:

- `# crc_table`: 256 lines `%02x %06x` (byte value, table entry);
- `# single_bit_syndromes 112`: 112 lines `%d %06x` (bit index, syndrome);
- `# error_table short` (56-bit messages) and `# error_table long` (112-bit messages): one line per
  table entry in table order, `%06x %d %d %d` (syndrome, number of errors, first bit, second bit;
  `-1` marks an unused bit). The struct's `padding` field is uninitialised in C and never printed.

Entry counts: `nfix 1` short 51 and long 107; `nfix 2` short 1326 and long 3831. The `nfix 2` mode
writes readsb's "Preparing error correction tables.. done." line to stderr.

### cpr_sweep

Evaluates readsb's real CPR decoders. Reads requests from stdin, one per line (`#` starts a
comment, blank lines are ignored), and writes one response per request. Integers are decimal;
doubles are anything `strtod` accepts, normally `%a` hex floats. Arguments follow the C parameter
order of `cpr.h`:

```text
airborne <even_lat> <even_lon> <odd_lat> <odd_lon> <fflag>
surface <reflat> <reflon> <even_lat> <even_lon> <odd_lat> <odd_lon> <fflag>
relative <reflat> <reflon> <cprlat> <cprlon> <fflag> <surface>
```

These call `decodeCPRairborne`, `decodeCPRsurface`, and `decodeCPRrelative`. The response is
`<rc> <lat> <lon>`: the C return value, then the two out-parameters as `%a`. The out-parameters are
initialised to `0.0` before the call and are printed whatever `rc` is, so a failing call shows
whatever the C code left in them. A malformed request (unknown verb, wrong field count, a field that
does not parse) prints `error <line>`.

### commb_dump

Runs readsb's real `decodeCommB` on Comm-B payloads. The BDS decoders are file-static, so `comm_b.c`
is unity-included. Reads requests from stdin, one per line (`#` starts a comment, blank lines are
ignored):

```text
<MB hex, 7 bytes> <DR> <correctedbits> <baro_alt_valid> <baro_alt> <baro_alt_unit>
```

- `DR` is 0-31, `correctedbits` is a non-negative integer, `baro_alt_valid` and `baro_alt_unit` are
  0 or 1 (`altitude_unit_t`: 0 feet, 1 meters), and `baro_alt` is a signed decimal integer.
- The harness zeroes a `struct modesMessage`, sets `msgtype` 20, copies the payload into `msg[4..10]`
  and `MB` as the DF20 path does, and sets `DR`, `correctedbits`, `baro_alt_valid`, `baro_alt`, and
  `baro_alt_unit`. Nothing else is set (`msgbits` stays 0).

Output is one block per request, ended by a blank line:

```text
mb <lowercase hex>
format <n>
score <candidate> <n>   (nine lines)
<name>=<value>          (every field, as decode_dump prints it)

```

- `format` is `commb_format` after `decodeCommB`; `decodeCommB` returns early, leaving it at
  `COMMB_UNKNOWN` (0), when `DR` is non-zero or `correctedbits` is positive.
- The `score` lines are the candidates' `store = false` scores in `decodeCommB`'s loop order: `Empty`,
  `BDS10`, `BDS20`, `BDS30`, `BDS17`, `BDS40`, `BDS50`, `BDS60`, `BDS44`. They are printed whether or
  not the early return above applies.
- The field dump has decode_dump's format, including the `callsign` rule. A malformed request prints
  `error <line>`.

## Adding a program

Drop a `.c` file in this directory. The Makefile compiles every `harness/*.c`, so neither it nor
`flake.nix` changes. A new file must be visible to git before nix can see it: run
`git add --intent-to-add harness/<name>.c`. To reach readsb's static functions, unity-build the
`.c` files as `config_dump.c` does; to use only its public functions, link against
`libreadsb.a` with a plain `#include "readsb.h"`. Document the program's I/O contract here.
