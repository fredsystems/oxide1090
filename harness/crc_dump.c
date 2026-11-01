// Copyright (C) 2026 Fred Clausen
// SPDX-License-Identifier: GPL-3.0-or-later

// crc_dump: prints readsb's CRC lookup table, single-bit syndromes, and the
// one-bit and two-bit error-correction tables. No input. See README.md for the
// output format.
//
// This program links readsb code and is therefore GPL-3.0-or-later like
// readsb itself.
//
// crc.h exposes only modesChecksum/modesChecksumDiagnose, not the static
// tables, so crc.c is unity-included. Every symbol crc.o defines is then
// defined here, so the linker never pulls crc.o out of libreadsb.a and there
// is no duplicate definition.

#include "crc.c"

// libreadsb.a lacks readsb.o, which defines the global state (crc.c's cmalloc
// reaches util.o, which reads it).
struct _Modes Modes;

// Referenced from code in the archive (util.o's neighbours); this program never
// reaches them.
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

static void dump_table(const char *name, const struct errorinfo *table, int size) {
    printf("# error_table %s\n", name);
    for (int i = 0; i < size; i++) {
        // padding is uninitialised in C and never printed.
        printf("%06x %d %d %d\n", table[i].syndrome, table[i].errors, table[i].bit[0], table[i].bit[1]);
    }
}

static void dump_mode(int fix_bits) {
    printf("# nfix %d\n", fix_bits);
    modesChecksumInit(fix_bits);

    printf("# crc_table\n");
    for (int i = 0; i < 256; i++) {
        printf("%02x %06x\n", i, crc_table[i]);
    }

    printf("# single_bit_syndromes %d\n", 112);
    for (int i = 0; i < 112; i++) {
        printf("%d %06x\n", i, single_bit_syndrome[i]);
    }

    dump_table("short", bitErrorTable_short, bitErrorTableSize_short);
    dump_table("long", bitErrorTable_long, bitErrorTableSize_long);
}

int main(void) {
    dump_mode(1);
    dump_mode(2);
    return 0;
}
