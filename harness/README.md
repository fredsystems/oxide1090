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

## Bench programs

C counterparts of the Rust benches (Tasks 03.13 and 03.14). Each times readsb's real functions, built
with readsb's `-O2` `CFLAGS` like every other harness program, over the same binary input file the
Rust bench writes, so the two sides see identical input. `bench.h` holds the shared helpers.

All seven share one contract:

```text
<program> <input-file> <iterations>
```

- `iterations` is a positive decimal integer: the number of timed passes over the records. The
  program first runs one untimed warm-up pass of each function, then times `iterations` passes with
  `clock_gettime(CLOCK_MONOTONIC)`.
- stdout is one line per measured function, `<id> <ns-per-op>`, with `ns-per-op` a decimal number with
  three decimals: elapsed time divided by (`iterations` times the operations in a pass). One
  operation is one record unless the table below says otherwise. The lines come in the order of the
  tables below.
- stderr carries only readsb's own messages (the `nfix` 2 table build writes `Preparing error
  correction tables.. done.`) and error text. Exit status is 0 on success and 2 on a usage error or
  an unreadable or invalid input file; the program then prints one line on stderr saying why.
- Every result is folded into a volatile sink once per pass so the compiler cannot drop the work.
- The input file is little-endian throughout: an 8-byte header, then `count` fixed-size records with
  no padding between them. The file length must be exactly `8 + count * record size`, and `count`
  must be non-zero.

```text
offset 0  4 bytes  magic (ASCII, per program, below)
offset 4  4 bytes  u32 record count
offset 8  ...      records
```

Records are described by offset within the record. Reserved bytes (`pad`) are written as zero and
ignored. Where a bench validates its input (stated per program), a violation exits 2 before any
timing.

readsb's asserts are live (it is built without `NDEBUG`), as they are in the reference binary:
`getbits`, `modesChecksum`, and `modesChecksumDiagnose` check their arguments and abort on a bad one,
so a generator must keep to the stated ranges.

### bench_bits

Magic `OBBT`. Times `getbit` and `getbits`, the `static inline` helpers in `mode_s.h`. Record size 16.

| Offset | Size | Field | Meaning                                                        |
| ------ | ---- | ----- | -------------------------------------------------------------- |
| 0      | 14   | frame | a Mode S frame (zero-padded when shorter than 14 bytes)        |
| 14     | 1    | first | first bit of the runtime range; also the bit `getbit_at` reads |
| 15     | 1    | last  | last bit of the runtime range                                  |

Validated: `1 <= first <= last <= 112` and `last - first <= 31`.

| Bench ID        | Operation (per record)                                                               | Rust bench              |
| --------------- | ------------------------------------------------------------------------------------ | ----------------------- |
| `getbits_9_32`  | `getbits(frame, 9, 32)`, the 24-bit address field; constant arguments                | `getbits::<9, 32, 14>`  |
| `getbits_25_56` | `getbits(frame, 25, 56)`, the widest range readsb uses (32 bits); constant arguments | `getbits::<25, 56, 14>` |
| `getbit_33`     | `getbit(frame, 33)`; constant argument                                               | `getbit::<33, 14>`      |
| `getbits_at`    | `getbits(frame, first, last)` with the record's runtime range                        | `getbits_at`            |
| `getbit_at`     | `getbit(frame, first)` with the record's runtime bit                                 | `getbit_at`             |

### bench_crc

Magic `OBCR`. Times `modesChecksum` and `modesChecksumDiagnose`. Record size 32.

| Offset | Size | Field   | Meaning                                                                           |
| ------ | ---- | ------- | --------------------------------------------------------------------------------- |
| 0      | 14   | frame   | a frame; the 56-bit checksum reads its first 7 bytes                              |
| 14     | 2    | pad     |                                                                                   |
| 16     | 4    | hit_one | u32 syndrome present in the `nfix` 1 112-bit error table                          |
| 20     | 4    | hit_two | u32 syndrome present in the `nfix` 2 112-bit error table (a 2-bit-error syndrome) |
| 24     | 4    | miss    | u32 non-zero syndrome present in neither table                                    |
| 28     | 4    | pad     |                                                                                   |

Validated: with `modesChecksumInit(1)` in force, every `hit_one` is found and every `miss` is not;
with `modesChecksumInit(2)`, every `hit_two` is found and every `miss` is not. Syndromes are non-zero.
`modesChecksumDiagnose` is always called with `bitlen` 112.

The checksum functions run first; then the `nfix` 1 table is in force for the one-bit IDs; then the
tables are rebuilt with `modesChecksumInit(2)` for the two-bit IDs.

| Bench ID                | Operation (per record)                            | Rust bench                             |
| ----------------------- | ------------------------------------------------- | -------------------------------------- |
| `modes_checksum_56`     | `modesChecksum(frame, 56)`                        | `modes_checksum`, `MessageBits::Short` |
| `modes_checksum_112`    | `modesChecksum(frame, 112)`                       | `modes_checksum`, `MessageBits::Long`  |
| `diagnose_one_bit_hit`  | `modesChecksumDiagnose(hit_one, 112)` at `nfix` 1 | `diagnose`, `OneBit`, hit              |
| `diagnose_one_bit_miss` | `modesChecksumDiagnose(miss, 112)` at `nfix` 1    | `diagnose`, `OneBit`, miss             |
| `diagnose_two_bit_hit`  | `modesChecksumDiagnose(hit_two, 112)` at `nfix` 2 | `diagnose`, `TwoBit`, hit              |
| `diagnose_two_bit_miss` | `modesChecksumDiagnose(miss, 112)` at `nfix` 2    | `diagnose`, `TwoBit`, miss             |

### bench_icao

Magic `OBIC`. Times `icaoFilterTest`, `icaoFilterAdd`, and `icaoFilterExpire`. Record size 8.

| Offset | Size | Field | Meaning                                                              |
| ------ | ---- | ----- | -------------------------------------------------------------------- |
| 0      | 4    | addr  | u32 address; the set added to the filter is the file's `addr` values |
| 4      | 4    | miss  | u32 address that is not in the set                                   |

Validated: after adding every `addr` to a fresh filter, every `addr` tests as present and every
`miss` as absent.

The test IDs run on a filter built once (`icaoFilterInit`, then `icaoFilterAdd` of every `addr`)
before timing. `icao_add` starts each pass with `icaoFilterInit()`, so the cost of growing the table
from its 256-bucket start is part of the add and the init is amortised over the pass.

`icao_expire` times `icaoFilterExpire` alone: a pass is 32 repetitions of an untimed fresh fill with
every `addr` followed by one timed `icaoFilterExpire()`. A pass is therefore 32 operations, not one
per record. The untimed fill is excluded by `bench_exclude_begin`/`bench_exclude_end` in `bench.h`,
which subtract its duration and one calibrated clock read per pair. A freshly filled filter is always
above the shrink threshold, so the timed call is the table clear and swap.

| Bench ID         | Operation                                                                  | Rust bench                           |
| ---------------- | -------------------------------------------------------------------------- | ------------------------------------ |
| `icao_test_hit`  | `icaoFilterTest(addr)`, per record                                         | `IcaoFilter::test`, present          |
| `icao_test_miss` | `icaoFilterTest(miss)`, per record                                         | `IcaoFilter::test`, absent           |
| `icao_add`       | `icaoFilterInit()`, then `icaoFilterAdd(addr)` for every record; per `add` | `IcaoFilter::add`, into a new filter |
| `icao_expire`    | one `icaoFilterExpire()` on a filter holding every `addr`; per call        | `IcaoFilter::expire`                 |

### bench_modeac

Magic `OBMA`. Times `modeAToModeC`. Record size 4. `modeACInit()` runs before timing.

| Offset | Size | Field  | Meaning                                                                                                                                                                                  |
| ------ | ---- | ------ | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| 0      | 4    | mode_a | u32 Mode A value in readsb's hex-encoded form (one octal digit per nibble, as `indexToModeA` produces: bits 0-2, 4-6, 8-10, 12-14); bits outside those are ignored by C's `modeAToIndex` |

| Bench ID           | Operation (per record) | Rust bench         |
| ------------------ | ---------------------- | ------------------ |
| `mode_a_to_mode_c` | `modeAToModeC(mode_a)` | `mode_a_to_mode_c` |

### bench_decode

Magic `OBDC`. Times `scoreModesMessage` and `decodeModesMessage`. Record size 20.

| Offset | Size | Field | Meaning                                                       |
| ------ | ---- | ----- | ------------------------------------------------------------- |
| 0      | 14   | frame | the frame, zero-padded to 14 bytes                            |
| 14     | 1    | len   | frame length in bytes: 7 or 14 (validated)                    |
| 15     | 1    | seed  | 1 if `icao` is added to the ICAO filter before timing, else 0 |
| 16     | 4    | icao  | u32 address to seed (ignored when `seed` is 0)                |

Setup follows `decode_dump` (see that program for the rationale): `Modes.nfix_crc` 1, `fixDF` 1,
`show_only` `BADDR`, readsb's defaults otherwise; `modesChecksumInit(1)`, `icaoFilterInit()`,
`modeACInit()`, `icaoFilterAdd(BADDR)`. A pass of its own then adds every record's `icao` with `seed`
set, before any timing, so the decoders see a populated filter. There are no Mode A/C (2-byte)
records.

A decode starts from a zeroed `struct modesMessage` into which the 14 frame bytes are copied, with
`msgbits` set to `len * 8` (the `decode_dump` setup); the zero and the copy are part of the timed
operation, so the Rust side builds a fresh message per record inside the timed loop as well. A decode
may add addresses to the filter, as it does in readsb.

| Bench ID               | Operation (per record)                               | Rust bench        |
| ---------------------- | ---------------------------------------------------- | ----------------- |
| `score_modes_message`  | `scoreModesMessage(frame, len * 8)`                  | `Decoder::score`  |
| `decode_modes_message` | zero a message, copy the frame, `decodeModesMessage` | `Decoder::decode` |

### bench_commb

Magic `OBCB`. Times `decodeCommB`. Record size 16.

| Offset | Size | Field          | Meaning                                                                                  |
| ------ | ---- | -------------- | ---------------------------------------------------------------------------------------- |
| 0      | 7    | mb             | the Comm-B payload                                                                       |
| 7      | 1    | dr             | downlink request, 0-31 (validated)                                                       |
| 8      | 1    | correctedbits  | bits corrected in the frame (any value; a positive one makes `decodeCommB` return early) |
| 9      | 1    | baro_alt_valid | 0 or 1 (validated)                                                                       |
| 10     | 1    | baro_alt_unit  | 0 feet, 1 meters (validated)                                                             |
| 11     | 1    | pad            |                                                                                          |
| 12     | 4    | baro_alt       | i32 DF20 altitude                                                                        |

Message setup is `commb_dump`'s: a zeroed `struct modesMessage` with `msgtype` 20, `mb` in `msg[4..10]` and `MB`, then
`DR`, `correctedbits`, `baro_alt_valid`, `baro_alt`, and `baro_alt_unit`; `msgbits` stays 0. The setup is part of
the timed operation, as in `bench_decode`.

| Bench ID        | Operation (per record)                 | Rust bench      |
| --------------- | -------------------------------------- | --------------- |
| `decode_comm_b` | zero and fill a message, `decodeCommB` | `decode_comm_b` |

### bench_cpr

Magic `OBCP`. Times `decodeCPRairborne`, `decodeCPRsurface`, and `decodeCPRrelative`. Record size 48.
The program links `cpr.o` only.

| Offset | Size | Field    | Meaning                                                |
| ------ | ---- | -------- | ------------------------------------------------------ |
| 0      | 8    | reflat   | f64 reference latitude (IEEE 754 binary64)             |
| 8      | 8    | reflon   | f64 reference longitude                                |
| 16     | 4    | even_lat | i32 even-frame CPR latitude                            |
| 20     | 4    | even_lon | i32 even-frame CPR longitude                           |
| 24     | 4    | odd_lat  | i32 odd-frame CPR latitude                             |
| 28     | 4    | odd_lon  | i32 odd-frame CPR longitude                            |
| 32     | 4    | cprlat   | i32 CPR latitude for the relative decode               |
| 36     | 4    | cprlon   | i32 CPR longitude for the relative decode              |
| 40     | 4    | fflag    | i32, 0 or 1 (which frame is the latest)                |
| 44     | 4    | surface  | i32, 0 or 1 (the relative decode's `surface` argument) |

Each function takes the record's fields in the C parameter order of `cpr.h`:

- `decodeCPRairborne(even_lat, even_lon, odd_lat, odd_lon, fflag, &lat, &lon)`;
- `decodeCPRsurface(reflat, reflon, even_lat, even_lon, odd_lat, odd_lon, fflag, &lat, &lon)`;
- `decodeCPRrelative(reflat, reflon, cprlat, cprlon, fflag, surface, &lat, &lon)`.

The return code and both out-parameters (as IEEE bits) are folded into the sink, so a failing decode
costs what it costs; the generator controls the success mix.

| Bench ID              | Operation (per record) | Rust bench            |
| --------------------- | ---------------------- | --------------------- |
| `decode_cpr_airborne` | `decodeCPRairborne`    | `decode_cpr_airborne` |
| `decode_cpr_surface`  | `decodeCPRsurface`     | `decode_cpr_surface`  |
| `decode_cpr_relative` | `decodeCPRrelative`    | `decode_cpr_relative` |

## Adding a program

Drop a `.c` file in this directory. The Makefile compiles every `harness/*.c`, so neither it nor
`flake.nix` changes. A new file must be visible to git before nix can see it: run
`git add --intent-to-add harness/<name>.c`. To reach readsb's static functions, unity-build the
`.c` files as `config_dump.c` does; to use only its public functions, link against
`libreadsb.a` with a plain `#include "readsb.h"`. Document the program's I/O contract here.
