// Copyright (C) 2026 Fred Clausen
// SPDX-License-Identifier: GPL-3.0-or-later

// bench_modeac: times readsb's modeAToModeC. See README.md for the input
// format and bench ID.
//
// This program links readsb code (mode_ac.o from libreadsb.a) and is
// therefore GPL-3.0-or-later like readsb itself.

#include "readsb.h"

#include "bench.h"

#define RECORD_BYTES 4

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

static uint64_t pass_mode_a_to_mode_c(void *ctx) {
    struct bench_input *in = ctx;
    uint64_t acc = 0;
    for (uint32_t i = 0; i < in->count; i++) {
        acc += (uint64_t) (int64_t) modeAToModeC(bench_le32(in->records + (size_t) i * RECORD_BYTES));
    }
    bench_sink(acc);
    return in->count;
}

int main(int argc, char **argv) {
    uint64_t iterations = bench_iterations(argc, argv);
    struct bench_input in = bench_open(argv[1], "OBMA", RECORD_BYTES);

    modeACInit();

    bench_run("mode_a_to_mode_c", pass_mode_a_to_mode_c, &in, iterations);
    return 0;
}
