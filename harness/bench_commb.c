// Copyright (C) 2026 Fred Clausen
// SPDX-License-Identifier: GPL-3.0-or-later

// bench_commb: times readsb's decodeCommB over Comm-B (MB) payloads. See
// README.md for the input format and bench ID.
//
// This program links readsb code and is therefore GPL-3.0-or-later like
// readsb itself.
//
// decodeCommB is public, so comm_b.o is linked from libreadsb.a rather than
// unity-included (commb_dump.c unity-includes it only to reach the static BDS
// decoders). Message setup mirrors commb_dump.c, which mirrors the DF20 path of
// decodeModesMessage(): a zeroed struct modesMessage with msgtype 20, the
// payload in msg[4..10] and MB, then DR, correctedbits, and the DF20 altitude
// fields. The zero and the field setup are part of the timed operation.

#include "readsb.h"

#include "bench.h"

#define RECORD_BYTES 16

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

static uint64_t pass_decode_comm_b(void *ctx) {
    struct bench_input *in = ctx;
    uint64_t acc = 0;
    for (uint32_t i = 0; i < in->count; i++) {
        const uint8_t *record = in->records + (size_t) i * RECORD_BYTES;
        struct modesMessage mm;
        memset(&mm, 0, sizeof(mm));
        mm.msgtype = 20;
        memcpy(&mm.msg[4], record, sizeof(mm.MB));
        memcpy(mm.MB, record, sizeof(mm.MB));
        mm.DR = record[7];
        mm.correctedbits = record[8];
        mm.baro_alt_valid = record[9];
        mm.baro_alt_unit = record[10] ? UNIT_METERS : UNIT_FEET;
        mm.baro_alt = bench_le_i32(record + 12);
        decodeCommB(&mm);
        acc += (uint64_t) mm.commb_format + (uint64_t) (int64_t) mm.baro_alt;
    }
    bench_sink(acc);
    return in->count;
}

int main(int argc, char **argv) {
    uint64_t iterations = bench_iterations(argc, argv);
    struct bench_input in = bench_open(argv[1], "OBCB", RECORD_BYTES);

    for (uint32_t i = 0; i < in.count; i++) {
        const uint8_t *record = in.records + (size_t) i * RECORD_BYTES;
        if (record[7] > 31 || record[9] > 1 || record[10] > 1) {
            fprintf(stderr, "%s: record %u has DR %u, baro_alt_valid %u, baro_alt_unit %u out of range\n", argv[1],
                    (unsigned) i, record[7], record[9], record[10]);
            return 2;
        }
    }

    bench_run("decode_comm_b", pass_decode_comm_b, &in, iterations);
    return 0;
}
