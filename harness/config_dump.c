// Copyright (C) 2026 Fred Clausen
// SPDX-License-Identifier: GPL-3.0-or-later

// config_dump: runs readsb's real option parsing and prints the resulting
// configuration as `name=value` lines. See README.md for the output format.
//
// A unity build: readsb.c (with its main renamed), sdr_ifile.c, and
// sdr_beast.c are included unmodified so that the file-static functions
// configSetDefaults, parseCommandLine, and configAfterParse, and the
// file-static ifile and BeastSettings state, are reachable. Parse errors still
// exit() inside readsb's own code, so the exit status and stderr of a failing
// run are readsb's.

#define main readsb_real_main
#include "readsb.c"
#undef main
#include "sdr_ifile.c"
#include "sdr_beast.c"

#include <inttypes.h>
#include <stdio.h>
#include <string.h>

static void dump_i64(const char *name, long long value) {
    printf("%s=%lld\n", name, value);
}

static void dump_u64(const char *name, unsigned long long value) {
    printf("%s=%llu\n", name, value);
}

// float arguments are promoted to double by the call.
static void dump_float(const char *name, double value) {
    printf("%s=%a\n", name, value);
}

// Bytes 0x20-0x7e are literal except '"' and '\', everything else is \xHH.
static void dump_str(const char *name, const char *value) {
    if (!value) {
        printf("%s=(null)\n", name);
        return;
    }
    printf("%s=\"", name);
    for (const unsigned char *p = (const unsigned char *) value; *p; p++) {
        if (*p >= 0x20 && *p <= 0x7e && *p != '"' && *p != '\\') {
            putchar(*p);
        } else {
            printf("\\x%02x", *p);
        }
    }
    printf("\"\n");
}

static void dump_hex(const char *name, const void *data, size_t len) {
    printf("%s=", name);
    for (size_t i = 0; i < len; i++) {
        printf("%02x", ((const unsigned char *) data)[i]);
    }
    printf("\n");
}

#define DUMP(field) \
    _Generic((Modes.field), \
        char *: dump_str, \
        double: dump_float, \
        float: dump_float, \
        unsigned long: dump_u64, \
        unsigned long long: dump_u64, \
        default: dump_i64)(#field, Modes.field);

#define DUMP_UUID(field) dump_hex(#field, Modes.field, sizeof(Modes.field));

#define DUMP_CONNECTORS() dump_connectors();

static void dump_connectors(void) {
    dump_i64("net_connectors_count", Modes.net_connectors_count);
    for (int i = 0; i < Modes.net_connectors_count; i++) {
        const struct net_connector *c = &Modes.net_connectors[i];
        char name[64];
#define CONNECTOR_MEMBER(member, dump) \
    snprintf(name, sizeof(name), "net_connectors[%d]." #member, i); \
    dump(name, c->member);
        CONNECTOR_MEMBER(connect_string, dump_str)
        CONNECTOR_MEMBER(address, dump_str)
        CONNECTOR_MEMBER(address0, dump_str)
        CONNECTOR_MEMBER(address1, dump_str)
        CONNECTOR_MEMBER(port, dump_str)
        CONNECTOR_MEMBER(port0, dump_str)
        CONNECTOR_MEMBER(port1, dump_str)
        CONNECTOR_MEMBER(protocol, dump_str)
        CONNECTOR_MEMBER(uuid, dump_str)
        CONNECTOR_MEMBER(silent_fail, dump_i64)
#undef CONNECTOR_MEMBER
    }
}

static void dump_all(void) {
#include "config_fields.inc"
    dump_str("ifile.filename", ifile.filename);
    dump_i64("ifile.input_format", ifile.input_format);
    dump_i64("ifile.throttle", ifile.throttle);
    dump_i64("BeastSettings.filter_df045", BeastSettings.filter_df045);
    dump_i64("BeastSettings.filter_df1117", BeastSettings.filter_df1117);
    dump_i64("BeastSettings.mode_ac", BeastSettings.mode_ac);
    dump_i64("BeastSettings.mlat_timestamp", BeastSettings.mlat_timestamp);
    dump_i64("BeastSettings.fec", BeastSettings.fec);
    dump_i64("BeastSettings.crc", BeastSettings.crc);
}

// HARNESS_STAGE=defaults stops after configSetDefaults, HARNESS_STAGE=parse
// after parseCommandLine; anything else (or unset) runs configAfterParse too.
int main(int argc, char **argv) {
    const char *stage = getenv("HARNESS_STAGE");

    configSetDefaults();
    if (stage && !strcmp(stage, "defaults")) {
        dump_all();
        return 0;
    }

    parseCommandLine(argc, argv);
    if (stage && !strcmp(stage, "parse")) {
        dump_all();
        return 0;
    }

    configAfterParse();
    dump_all();
    return 0;
}
