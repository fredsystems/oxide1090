// Copyright (C) 2026 Fred Clausen
// SPDX-License-Identifier: GPL-3.0-or-later

// bench_cpr: times readsb's decodeCPRairborne, decodeCPRsurface, and
// decodeCPRrelative. See README.md for the input format and bench IDs.
//
// This program links readsb code (cpr.o from libreadsb.a) and is therefore
// GPL-3.0-or-later like readsb itself. cpr.c uses no global state.

#include "cpr.h"

#include "bench.h"

#define RECORD_BYTES 48

static uint64_t double_bits(double value) {
    uint64_t bits;
    memcpy(&bits, &value, sizeof(bits));
    return bits;
}

static uint64_t pass_airborne(void *ctx) {
    struct bench_input *in = ctx;
    uint64_t acc = 0;
    for (uint32_t i = 0; i < in->count; i++) {
        const uint8_t *r = in->records + (size_t) i * RECORD_BYTES;
        double lat = 0.0;
        double lon = 0.0;
        int rc = decodeCPRairborne(bench_le_i32(r + 16), bench_le_i32(r + 20), bench_le_i32(r + 24),
                                   bench_le_i32(r + 28), bench_le_i32(r + 40), &lat, &lon);
        acc += (uint64_t) (int64_t) rc + double_bits(lat) + double_bits(lon);
    }
    bench_sink(acc);
    return in->count;
}

static uint64_t pass_surface(void *ctx) {
    struct bench_input *in = ctx;
    uint64_t acc = 0;
    for (uint32_t i = 0; i < in->count; i++) {
        const uint8_t *r = in->records + (size_t) i * RECORD_BYTES;
        double lat = 0.0;
        double lon = 0.0;
        int rc = decodeCPRsurface(bench_le_f64(r), bench_le_f64(r + 8), bench_le_i32(r + 16), bench_le_i32(r + 20),
                                  bench_le_i32(r + 24), bench_le_i32(r + 28), bench_le_i32(r + 40), &lat, &lon);
        acc += (uint64_t) (int64_t) rc + double_bits(lat) + double_bits(lon);
    }
    bench_sink(acc);
    return in->count;
}

static uint64_t pass_relative(void *ctx) {
    struct bench_input *in = ctx;
    uint64_t acc = 0;
    for (uint32_t i = 0; i < in->count; i++) {
        const uint8_t *r = in->records + (size_t) i * RECORD_BYTES;
        double lat = 0.0;
        double lon = 0.0;
        int rc = decodeCPRrelative(bench_le_f64(r), bench_le_f64(r + 8), bench_le_i32(r + 32), bench_le_i32(r + 36),
                                   bench_le_i32(r + 40), bench_le_i32(r + 44), &lat, &lon);
        acc += (uint64_t) (int64_t) rc + double_bits(lat) + double_bits(lon);
    }
    bench_sink(acc);
    return in->count;
}

int main(int argc, char **argv) {
    uint64_t iterations = bench_iterations(argc, argv);
    struct bench_input in = bench_open(argv[1], "OBCP", RECORD_BYTES);

    bench_run("decode_cpr_airborne", pass_airborne, &in, iterations);
    bench_run("decode_cpr_surface", pass_surface, &in, iterations);
    bench_run("decode_cpr_relative", pass_relative, &in, iterations);
    return 0;
}
