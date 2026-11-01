// Copyright (C) 2026 Fred Clausen
// SPDX-License-Identifier: GPL-3.0-or-later

// bench_icao: times readsb's icaoFilterTest, icaoFilterAdd, and
// icaoFilterExpire. See README.md for the input format and bench IDs.
//
// This program links readsb code (icao_filter.o from libreadsb.a) and is
// therefore GPL-3.0-or-later like readsb itself.

#include "readsb.h"

#include "bench.h"

#define RECORD_BYTES 8

// icaoFilterExpire is timed on its own, a fixed number of fills per pass.
#define EXPIRE_REPETITIONS 32

// libreadsb.a lacks readsb.o, which defines the global state (icao_filter.c's
// cmalloc reaches util.o, which reads it).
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

static uint32_t record_addr(const struct bench_input *in, uint32_t i) {
    return bench_le32(in->records + (size_t) i * RECORD_BYTES);
}

static uint32_t record_miss(const struct bench_input *in, uint32_t i) {
    return bench_le32(in->records + (size_t) i * RECORD_BYTES + 4);
}

static void fill(const struct bench_input *in) {
    icaoFilterInit();
    for (uint32_t i = 0; i < in->count; i++) {
        icaoFilterAdd(record_addr(in, i));
    }
}

static uint64_t pass_test_hit(void *ctx) {
    struct bench_input *in = ctx;
    uint64_t acc = 0;
    for (uint32_t i = 0; i < in->count; i++) {
        acc += (uint64_t) icaoFilterTest(record_addr(in, i));
    }
    bench_sink(acc);
    return in->count;
}

static uint64_t pass_test_miss(void *ctx) {
    struct bench_input *in = ctx;
    uint64_t acc = 0;
    for (uint32_t i = 0; i < in->count; i++) {
        acc += (uint64_t) icaoFilterTest(record_miss(in, i));
    }
    bench_sink(acc);
    return in->count;
}

// One fresh filter per pass, so the cost of growing it is part of the add.
static uint64_t pass_add(void *ctx) {
    struct bench_input *in = ctx;
    icaoFilterInit();
    for (uint32_t i = 0; i < in->count; i++) {
        icaoFilterAdd(record_addr(in, i));
    }
    bench_sink(in->count);
    return in->count;
}

// Only icaoFilterExpire is timed: each repetition refills a fresh filter with
// every address (untimed), then expires it once.
static uint64_t pass_expire(void *ctx) {
    struct bench_input *in = ctx;
    for (int rep = 0; rep < EXPIRE_REPETITIONS; rep++) {
        uint64_t begin = bench_exclude_begin();
        fill(in);
        bench_exclude_end(begin);
        icaoFilterExpire();
    }
    bench_sink(in->count);
    return EXPIRE_REPETITIONS;
}

int main(int argc, char **argv) {
    uint64_t iterations = bench_iterations(argc, argv);
    struct bench_input in = bench_open(argv[1], "OBIC", RECORD_BYTES);

    fill(&in);
    for (uint32_t i = 0; i < in.count; i++) {
        if (!icaoFilterTest(record_addr(&in, i)) || icaoFilterTest(record_miss(&in, i))) {
            fprintf(stderr, "%s: record %u: addr %06x must be in the set and miss %06x must not be\n", argv[1], (unsigned) i,
                    (unsigned) record_addr(&in, i), (unsigned) record_miss(&in, i));
            return 2;
        }
    }

    bench_run("icao_test_hit", pass_test_hit, &in, iterations);
    bench_run("icao_test_miss", pass_test_miss, &in, iterations);
    bench_run("icao_add", pass_add, &in, iterations);
    bench_run("icao_expire", pass_expire, &in, iterations);

    icaoFilterDestroy();
    return 0;
}
