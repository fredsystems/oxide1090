// Copyright (C) 2026 Fred Clausen
// SPDX-License-Identifier: GPL-3.0-or-later

// bench_decode: times readsb's scoreModesMessage and decodeModesMessage over a
// frame list. See README.md for the input format and bench IDs.
//
// This program links readsb code (libreadsb.a, built from the pinned readsb
// sources) and is therefore GPL-3.0-or-later like readsb itself.
//
// Start-up and per-message setup follow decode_dump.c (and so modesInit() and
// the Beast network-input path): the configuration is readsb's defaults
// (nfix_crc 1, fixDF 1, show_only BADDR), the CRC tables are built for nfix 1,
// and each decoded message starts as a zeroed struct modesMessage holding the
// frame bytes zero-padded to 14 and `msgbits`. The zero and copy are part of
// the timed operation. The ICAO filter is seeded with the records' addresses in
// a pass of its own before any timing, so decode sees the same known-aircraft
// state a receiver in steady state would.

#include "readsb.h"

#include "bench.h"

#define RECORD_BYTES 20

// libreadsb.a lacks readsb.o, which defines the global state.
struct _Modes Modes;

void setExit(int arg) {
    (void) arg;
}

void printACASInfoShort(uint32_t addr, unsigned char *MV, struct aircraft *a, struct modesMessage *mm, int64_t now) {
    (void) addr;
    (void) MV;
    (void) a;
    (void) mm;
    (void) now;
}

static uint64_t pass_score(void *ctx) {
    struct bench_input *in = ctx;
    uint64_t acc = 0;
    for (uint32_t i = 0; i < in->count; i++) {
        uint8_t *record = in->records + (size_t) i * RECORD_BYTES;
        acc += (uint64_t) (int64_t) scoreModesMessage(record, record[14] * 8);
    }
    bench_sink(acc);
    return in->count;
}

static uint64_t pass_decode(void *ctx) {
    struct bench_input *in = ctx;
    uint64_t acc = 0;
    for (uint32_t i = 0; i < in->count; i++) {
        const uint8_t *record = in->records + (size_t) i * RECORD_BYTES;
        struct modesMessage mm;
        memset(&mm, 0, sizeof(mm));
        memcpy(mm.msg, record, MODES_LONG_MSG_BYTES);
        mm.msgbits = record[14] * 8;
        int result = decodeModesMessage(&mm);
        acc += (uint64_t) (int64_t) result + mm.addr + (uint64_t) mm.msgtype + mm.crc;
    }
    bench_sink(acc);
    return in->count;
}

int main(int argc, char **argv) {
    uint64_t iterations = bench_iterations(argc, argv);
    struct bench_input in = bench_open(argv[1], "OBDC", RECORD_BYTES);

    for (uint32_t i = 0; i < in.count; i++) {
        unsigned len = in.records[(size_t) i * RECORD_BYTES + 14];
        if (len != MODES_SHORT_MSG_BYTES && len != MODES_LONG_MSG_BYTES) {
            fprintf(stderr, "%s: record %u has length %u; expected 7 or 14\n", argv[1], (unsigned) i, len);
            return 2;
        }
    }

    Modes.nfix_crc = 1;
    Modes.fixDF = 1;
    Modes.show_only = BADDR;
    modesChecksumInit(Modes.nfix_crc);
    icaoFilterInit();
    modeACInit();
    icaoFilterAdd(Modes.show_only);

    for (uint32_t i = 0; i < in.count; i++) {
        const uint8_t *record = in.records + (size_t) i * RECORD_BYTES;
        if (record[15]) {
            icaoFilterAdd(bench_le32(record + 16));
        }
    }

    bench_run("score_modes_message", pass_score, &in, iterations);
    bench_run("decode_modes_message", pass_decode, &in, iterations);
    return 0;
}
