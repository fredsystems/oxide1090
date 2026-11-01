// Copyright (C) 2026 Fred Clausen
// SPDX-License-Identifier: GPL-3.0-or-later

// bench_bits: times readsb's getbit / getbits (the inline helpers in mode_s.h)
// over 14-byte frames. See README.md for the input format and bench IDs.
//
// This program uses readsb code and is therefore GPL-3.0-or-later like readsb
// itself. getbit and getbits are `static inline` in a header, so nothing from
// libreadsb.a is needed; the readsb build's asserts (no NDEBUG) are live, as
// they are in readsb itself.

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

static uint64_t pass_getbits_9_32(void *ctx) {
    struct bench_input *in = ctx;
    uint64_t acc = 0;
    for (uint32_t i = 0; i < in->count; i++) {
        acc += getbits(in->records + (size_t) i * RECORD_BYTES, 9, 32);
    }
    bench_sink(acc);
    return in->count;
}

static uint64_t pass_getbits_25_56(void *ctx) {
    struct bench_input *in = ctx;
    uint64_t acc = 0;
    for (uint32_t i = 0; i < in->count; i++) {
        acc += getbits(in->records + (size_t) i * RECORD_BYTES, 25, 56);
    }
    bench_sink(acc);
    return in->count;
}

static uint64_t pass_getbit_33(void *ctx) {
    struct bench_input *in = ctx;
    uint64_t acc = 0;
    for (uint32_t i = 0; i < in->count; i++) {
        acc += getbit(in->records + (size_t) i * RECORD_BYTES, 33);
    }
    bench_sink(acc);
    return in->count;
}

static uint64_t pass_getbits_at(void *ctx) {
    struct bench_input *in = ctx;
    uint64_t acc = 0;
    for (uint32_t i = 0; i < in->count; i++) {
        uint8_t *record = in->records + (size_t) i * RECORD_BYTES;
        acc += getbits(record, record[14], record[15]);
    }
    bench_sink(acc);
    return in->count;
}

static uint64_t pass_getbit_at(void *ctx) {
    struct bench_input *in = ctx;
    uint64_t acc = 0;
    for (uint32_t i = 0; i < in->count; i++) {
        uint8_t *record = in->records + (size_t) i * RECORD_BYTES;
        acc += getbit(record, record[14]);
    }
    bench_sink(acc);
    return in->count;
}

int main(int argc, char **argv) {
    uint64_t iterations = bench_iterations(argc, argv);
    struct bench_input in = bench_open(argv[1], "OBBT", RECORD_BYTES);

    // getbits asserts its range; reject a bad record up front with a message.
    for (uint32_t i = 0; i < in.count; i++) {
        const uint8_t *record = in.records + (size_t) i * RECORD_BYTES;
        unsigned first = record[14];
        unsigned last = record[15];
        if (first < 1 || first > last || last - first > 31 || last > MODES_LONG_MSG_BITS) {
            fprintf(stderr, "%s: record %u has an invalid bit range %u..%u\n", argv[1], (unsigned) i, first, last);
            return 2;
        }
    }

    bench_run("getbits_9_32", pass_getbits_9_32, &in, iterations);
    bench_run("getbits_25_56", pass_getbits_25_56, &in, iterations);
    bench_run("getbit_33", pass_getbit_33, &in, iterations);
    bench_run("getbits_at", pass_getbits_at, &in, iterations);
    bench_run("getbit_at", pass_getbit_at, &in, iterations);
    return 0;
}
