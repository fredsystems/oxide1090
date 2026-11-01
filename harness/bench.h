// Copyright (C) 2026 Fred Clausen
// SPDX-License-Identifier: GPL-3.0-or-later

// bench.h: timing and input helpers shared by the harness bench_* programs.
// See README.md for each program's input format and bench IDs.
//
// Every function is `static inline` so a program that uses only some of them
// still builds under readsb's -Wall -Werror.

#ifndef OXIDE1090_HARNESS_BENCH_H
#define OXIDE1090_HARNESS_BENCH_H

#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>

// Bench input files start with a 4-byte magic and a little-endian u32 record
// count, followed by that many fixed-size records.
#define BENCH_HEADER_BYTES 8

static volatile uint64_t bench_sink_value;

// Keeps the work whose result is folded into `value` observable, so the
// compiler cannot drop it. Call once per pass, not once per operation.
static inline void bench_sink(uint64_t value) {
    bench_sink_value = bench_sink_value ^ value;
}

static inline uint64_t bench_now_ns(void) {
    struct timespec ts;
    clock_gettime(CLOCK_MONOTONIC, &ts);
    return (uint64_t) ts.tv_sec * 1000000000ULL + (uint64_t) ts.tv_nsec;
}

// One pass over the program's records, performing one operation per record
// (or per repetition, for a function that documents otherwise). Returns the
// number of operations the pass performed.
typedef uint64_t (*bench_fn)(void *ctx);

// Time spent inside bench_exclude_begin()/bench_exclude_end() pairs, which
// bench_run() subtracts from the measured time.
static uint64_t bench_excluded_ns;

// The cost of one clock read, measured on first use.
static inline uint64_t bench_clock_cost_ns(void) {
    static uint64_t cost;
    if (!cost) {
        enum { READS = 1000 };
        uint64_t start = bench_now_ns();
        uint64_t last = start;
        for (int i = 0; i < READS; i++) {
            last = bench_now_ns();
        }
        cost = (last - start) / READS;
        if (!cost) {
            cost = 1;
        }
    }
    return cost;
}

// Brackets untimed setup inside a pass. Use sparingly: each pair costs two
// clock reads, which bench_exclude_end() compensates for with the measured
// cost of one read.
static inline uint64_t bench_exclude_begin(void) {
    (void) bench_clock_cost_ns();
    return bench_now_ns();
}

static inline void bench_exclude_end(uint64_t begin) {
    bench_excluded_ns += (bench_now_ns() - begin) + bench_clock_cost_ns();
}

// Runs one warm-up pass, then `iterations` timed passes, and prints
// `<name> <ns-per-op>` with three decimals.
static inline void bench_run(const char *name, bench_fn fn, void *ctx, uint64_t iterations) {
    uint64_t ops = fn(ctx);
    if (!ops) {
        fprintf(stderr, "bench: %s performed no operations\n", name);
        exit(2);
    }

    bench_excluded_ns = 0;
    uint64_t start = bench_now_ns();
    for (uint64_t i = 0; i < iterations; i++) {
        (void) fn(ctx);
    }
    uint64_t elapsed = bench_now_ns() - start;
    elapsed = elapsed > bench_excluded_ns ? elapsed - bench_excluded_ns : 0;

    printf("%s %.3f\n", name, (double) elapsed / ((double) iterations * (double) ops));
    fflush(stdout);
}

// Reads a whole file; exits with a message on failure. The buffer is never
// freed (the programs are short-lived).
static inline uint8_t *bench_read_file(const char *path, size_t *len_out) {
    FILE *file = fopen(path, "rb");
    if (!file) {
        perror(path);
        exit(2);
    }
    if (fseek(file, 0, SEEK_END) != 0) {
        perror(path);
        exit(2);
    }
    long size = ftell(file);
    if (size < 0 || fseek(file, 0, SEEK_SET) != 0) {
        perror(path);
        exit(2);
    }
    uint8_t *data = malloc(size ? (size_t) size : 1);
    if (!data || fread(data, 1, (size_t) size, file) != (size_t) size) {
        fprintf(stderr, "%s: cannot read file\n", path);
        exit(2);
    }
    fclose(file);
    *len_out = (size_t) size;
    return data;
}

static inline uint16_t bench_le16(const uint8_t *p) {
    return (uint16_t) (p[0] | p[1] << 8);
}

static inline uint32_t bench_le32(const uint8_t *p) {
    return (uint32_t) p[0] | (uint32_t) p[1] << 8 | (uint32_t) p[2] << 16 | (uint32_t) p[3] << 24;
}

static inline int32_t bench_le_i32(const uint8_t *p) {
    uint32_t bits = bench_le32(p);
    int32_t value;
    memcpy(&value, &bits, sizeof(value));
    return value;
}

static inline double bench_le_f64(const uint8_t *p) {
    uint64_t bits = (uint64_t) bench_le32(p) | (uint64_t) bench_le32(p + 4) << 32;
    double value;
    memcpy(&value, &bits, sizeof(value));
    return value;
}

struct bench_input {
    uint8_t *records;
    uint32_t count;
};

// Reads and validates `path`: the 4-byte magic must match, the record count
// must be non-zero, and the file length must be exactly the header plus
// count * record_size. Exits with a message otherwise.
static inline struct bench_input bench_open(const char *path, const char *magic, size_t record_size) {
    size_t len;
    uint8_t *data = bench_read_file(path, &len);
    if (len < BENCH_HEADER_BYTES || memcmp(data, magic, 4) != 0) {
        fprintf(stderr, "%s: not a %.4s bench input\n", path, magic);
        exit(2);
    }
    uint32_t count = bench_le32(data + 4);
    if (!count || (len - BENCH_HEADER_BYTES) / record_size != count || (len - BENCH_HEADER_BYTES) % record_size) {
        fprintf(stderr, "%s: record count %u does not match the file length %zu (record size %zu)\n", path,
                (unsigned) count, len, record_size);
        exit(2);
    }
    struct bench_input input = {data + BENCH_HEADER_BYTES, count};
    return input;
}

// Parses `<program> <input-file> <iterations>`; exits with usage on error.
static inline uint64_t bench_iterations(int argc, char **argv) {
    if (argc != 3) {
        fprintf(stderr, "usage: %s <input-file> <iterations>\n", argc > 0 ? argv[0] : "bench");
        exit(2);
    }
    char *end;
    unsigned long long value = strtoull(argv[2], &end, 10);
    if (!*argv[2] || *end || !value || *argv[2] == '-') {
        fprintf(stderr, "%s: iterations must be a positive decimal integer\n", argv[0]);
        exit(2);
    }
    return (uint64_t) value;
}

#endif
