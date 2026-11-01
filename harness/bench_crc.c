// Copyright (C) 2026 Fred Clausen
// SPDX-License-Identifier: GPL-3.0-or-later

// bench_crc: times readsb's modesChecksum over frames and
// modesChecksumDiagnose over syndrome lists at nfix 1 and nfix 2. See
// README.md for the input format and bench IDs.
//
// This program links readsb code (crc.o from libreadsb.a) and is therefore
// GPL-3.0-or-later like readsb itself.

#include "readsb.h"

#include "bench.h"

#define RECORD_BYTES 32

// libreadsb.a lacks readsb.o, which defines the global state (crc.c's cmalloc
// reaches util.o, which reads it).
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

static uint64_t pass_checksum_56(void *ctx) {
    struct bench_input *in = ctx;
    uint64_t acc = 0;
    for (uint32_t i = 0; i < in->count; i++) {
        acc += modesChecksum(in->records + (size_t) i * RECORD_BYTES, MODES_SHORT_MSG_BITS);
    }
    bench_sink(acc);
    return in->count;
}

static uint64_t pass_checksum_112(void *ctx) {
    struct bench_input *in = ctx;
    uint64_t acc = 0;
    for (uint32_t i = 0; i < in->count; i++) {
        acc += modesChecksum(in->records + (size_t) i * RECORD_BYTES, MODES_LONG_MSG_BITS);
    }
    bench_sink(acc);
    return in->count;
}

// Offsets of the three syndromes within a record.
#define HIT_ONE 16
#define HIT_TWO 20
#define MISS 24

static uint64_t diagnose_pass(const struct bench_input *in, size_t offset) {
    uint64_t acc = 0;
    for (uint32_t i = 0; i < in->count; i++) {
        uint32_t syndrome = bench_le32(in->records + (size_t) i * RECORD_BYTES + offset);
        // The table entry's address is folded in so the lookup is kept.
        acc += (uint64_t) (uintptr_t) modesChecksumDiagnose(syndrome, MODES_LONG_MSG_BITS);
    }
    bench_sink(acc);
    return in->count;
}

static uint64_t pass_diagnose_hit_one(void *ctx) {
    return diagnose_pass(ctx, HIT_ONE);
}

static uint64_t pass_diagnose_hit_two(void *ctx) {
    return diagnose_pass(ctx, HIT_TWO);
}

static uint64_t pass_diagnose_miss(void *ctx) {
    return diagnose_pass(ctx, MISS);
}

// Every syndrome at `offset` must be non-zero and (for hits) found, or (for
// misses) not found, in the 112-bit table now in force.
static void check_syndromes(const char *path, const struct bench_input *in, size_t offset, int want_hit, const char *what) {
    for (uint32_t i = 0; i < in->count; i++) {
        uint32_t syndrome = bench_le32(in->records + (size_t) i * RECORD_BYTES + offset);
        int hit = syndrome != 0 && modesChecksumDiagnose(syndrome, MODES_LONG_MSG_BITS) != NULL;
        if (syndrome == 0 || hit != want_hit) {
            fprintf(stderr, "%s: record %u: %s syndrome %06x is %s the table\n", path, (unsigned) i, what, (unsigned) syndrome,
                    syndrome == 0 ? "zero, not in" : (hit ? "in" : "not in"));
            exit(2);
        }
    }
}

int main(int argc, char **argv) {
    uint64_t iterations = bench_iterations(argc, argv);
    struct bench_input in = bench_open(argv[1], "OBCR", RECORD_BYTES);

    modesChecksumInit(1);
    check_syndromes(argv[1], &in, HIT_ONE, 1, "hit_one");
    check_syndromes(argv[1], &in, MISS, 0, "miss");

    bench_run("modes_checksum_56", pass_checksum_56, &in, iterations);
    bench_run("modes_checksum_112", pass_checksum_112, &in, iterations);
    bench_run("diagnose_one_bit_hit", pass_diagnose_hit_one, &in, iterations);
    bench_run("diagnose_one_bit_miss", pass_diagnose_miss, &in, iterations);

    crcCleanupTables();
    modesChecksumInit(2);
    check_syndromes(argv[1], &in, HIT_TWO, 1, "hit_two");
    check_syndromes(argv[1], &in, MISS, 0, "miss");

    bench_run("diagnose_two_bit_hit", pass_diagnose_hit_two, &in, iterations);
    bench_run("diagnose_two_bit_miss", pass_diagnose_miss, &in, iterations);

    crcCleanupTables();
    return 0;
}
