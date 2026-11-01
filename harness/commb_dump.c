// Copyright (C) 2026 Fred Clausen
// SPDX-License-Identifier: GPL-3.0-or-later

// commb_dump: runs readsb's real decodeCommB on Comm-B (MB) payloads read from
// stdin and prints the inferred format, each BDS candidate's score, and every
// field of the resulting struct modesMessage. See README.md for the input
// grammar and output format.
//
// This program links readsb code and is therefore GPL-3.0-or-later like
// readsb itself.
//
// The BDS decoders and the candidate table are file-static in comm_b.c, so
// comm_b.c is unity-included. Every symbol comm_b.o defines (decodeCommB,
// checkAcasRaValid) is then defined here, so the linker never pulls comm_b.o
// out of libreadsb.a and there is no duplicate definition.
//
// Message setup mirrors the DF20 path of decodeModesMessage() in mode_s.c: a
// zeroed struct modesMessage with msgtype 20 and the payload in both msg[4..10]
// and MB, then the fields the request names (DR, correctedbits, and the DF20
// altitude that BDS 4,0 and 5,0 consult). Nothing else is set; in particular
// msgbits stays 0.

#include "comm_b.c"

#include <inttypes.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

_Static_assert(sizeof(struct modesMessage) == 600,
               "struct modesMessage changed: update decode_dump.c, commb_dump.c, and the Rust ModesMessage");

// libreadsb.a lacks readsb.o, which defines the global state.
struct _Modes Modes;

// Referenced from code in the archive; only reached by paths this program never
// runs (shutdown requests, ACAS JSON output).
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

// The field dump below is a copy of decode_dump.c's; keep them in step.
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

static void dump_hex(const char *name, const unsigned char *data, size_t len) {
    printf("%s=", name);
    for (size_t i = 0; i < len; i++) {
        printf("%02x", data[i]);
    }
    printf("\n");
}

// The text up to the first NUL (at most max bytes), bytes 0x20-0x7e literal
// except '"' and '\', everything else \xHH.
static void dump_cstr(const char *name, const char *value, size_t max) {
    printf("%s=\"", name);
    for (size_t i = 0; i < max && value[i]; i++) {
        unsigned char c = (unsigned char) value[i];
        if (c >= 0x20 && c <= 0x7e && c != '"' && c != '\\') {
            putchar(c);
        } else {
            printf("\\x%02x", c);
        }
    }
    printf("\"\n");
}

#define F(field) \
    _Generic((mm->field), \
        float: dump_float, \
        double: dump_float, \
        unsigned int: dump_u64, \
        unsigned long: dump_u64, \
        unsigned long long: dump_u64, \
        default: dump_i64)(#field, mm->field);

#define H(field) dump_hex(#field, mm->field, sizeof(mm->field));

// Every leaf of struct modesMessage in declaration order, except the three
// pointer members. callsign is the only char array.
static void dump_message(const struct modesMessage *mm) {
    H(msg) H(verbatim)
    F(signalLevel)
    F(timestamp) F(sysTimestamp) F(receiverId)
    F(msgtype) F(msgbits) F(score) F(receiverCountMlat) F(mlatEPU) F(correctedbits) F(decodeResult)
    F(crc) F(addr) F(maybe_addr) F(addrtype)
    F(remote) F(sbs_in) F(address_reliable) F(sbsMsgType) F(reduce_forward) F(garbage) F(duplicate)
    F(duplicate_checked) F(pos_bad) F(pos_ignore) F(pos_old) F(pos_receiver_range_exceeded)
    F(trackUnreliable) F(speedUnreliable) F(in_disc_cache) F(jsonPositionOutputEmit)
    F(source)
    F(IID) F(AA) F(AC) F(CA) F(CC) F(CF) F(DR) F(FS) F(ID) F(KE) F(ND) F(RI) F(SL) F(UM) F(VS)
    F(metype) F(mesub)
    H(MB) H(MD) H(ME) H(MV)
    F(baro_alt_valid) F(geom_alt_valid) F(track_valid) F(track_rate_valid) F(heading_valid)
    F(roll_valid) F(gs_valid) F(ias_valid) F(tas_valid) F(mach_valid) F(baro_rate_valid)
    F(geom_rate_valid) F(squawk_valid) F(callsign_valid) F(cpr_valid) F(cpr_odd) F(cpr_decoded)
    F(cpr_relative) F(category_valid) F(geom_delta_valid) F(from_mlat) F(from_tisb) F(spi_valid)
    F(spi) F(alert_valid) F(alert) F(emergency_valid) F(sbs_pos_valid) F(alt_q_bit) F(acas_ra_valid)
    F(geom_alt_derived) F(wind_valid) F(oat_valid) F(static_pressure_valid) F(turbulence_valid)
    F(humidity_valid) F(met_source_valid) F(squawk_emergency_valid) F(squawk_emergency)
    F(baro_alt) F(baro_alt_unit) F(geom_alt) F(geom_alt_unit) F(geom_delta)
    F(heading) F(heading_type) F(track_rate) F(roll)
    F(gs.v0) F(gs.v2) F(gs.selected)
    F(ias) F(tas) F(mach) F(baro_rate) F(geom_rate)
    dump_cstr("callsign", mm->callsign, 8);
    F(squawkHex) F(squawkDec) F(category) F(emergency)
    F(cpr_type) F(cpr_lat) F(cpr_lon) F(cpr_nucp) F(airground)
    F(decoded_lat) F(decoded_lon) F(decoded_nic) F(decoded_rc)
    F(distance_traveled) F(receiver_distance) F(calculated_track)
    F(wind_speed) F(wind_direction) F(oat) F(static_pressure) F(turbulence) F(humidity) F(met_source)
    F(commb_format)
    F(accuracy.nic_a_valid) F(accuracy.nic_b_valid) F(accuracy.nic_c_valid) F(accuracy.nic_baro_valid)
    F(accuracy.nac_p_valid) F(accuracy.nac_v_valid) F(accuracy.gva_valid) F(accuracy.sda_valid)
    F(accuracy.nic_a) F(accuracy.nic_b) F(accuracy.nic_c) F(accuracy.nic_baro)
    F(accuracy.nac_p) F(accuracy.nac_v) F(accuracy.sil) F(accuracy.gva) F(accuracy.sda)
    F(accuracy.sil_type)
    F(opstatus.sil_type) F(opstatus.tah) F(opstatus.hrd) F(opstatus.track_angle)
    F(opstatus.cc_lw) F(opstatus.cc_antenna_offset)
    F(opstatus.valid) F(opstatus.version) F(opstatus.om_acas_ra) F(opstatus.om_ident)
    F(opstatus.om_atc) F(opstatus.om_saf) F(opstatus.cc_acas) F(opstatus.cc_cdti)
    F(opstatus.cc_1090_in) F(opstatus.cc_arv) F(opstatus.cc_ts) F(opstatus.cc_tc)
    F(opstatus.cc_uat_in) F(opstatus.cc_poa) F(opstatus.cc_b2_low) F(opstatus.cc_lw_valid)
    F(nav.fms_altitude) F(nav.mcp_altitude) F(nav.qnh) F(nav.heading)
    F(nav.heading_valid) F(nav.fms_altitude_valid) F(nav.mcp_altitude_valid) F(nav.qnh_valid)
    F(nav.modes_valid) F(nav.heading_type) F(nav.altitude_source) F(nav.modes)
}

#undef F
#undef H

static void trim(char *line) {
    char *hash = strchr(line, '#');
    if (hash) {
        *hash = '\0';
    }
    size_t len = strlen(line);
    while (len && (line[len - 1] == ' ' || line[len - 1] == '\t' || line[len - 1] == '\r' || line[len - 1] == '\n')) {
        line[--len] = '\0';
    }
}

static int hex_value(char c) {
    if (c >= '0' && c <= '9') {
        return c - '0';
    }
    if (c >= 'a' && c <= 'f') {
        return c - 'a' + 10;
    }
    if (c >= 'A' && c <= 'F') {
        return c - 'A' + 10;
    }
    return -1;
}

// Exactly 7 bytes of hex; returns 0 on success.
static int parse_mb(const char *text, unsigned char *out) {
    if (strlen(text) != 2 * sizeof(((struct modesMessage *) 0)->MB)) {
        return -1;
    }
    for (size_t i = 0; i < sizeof(((struct modesMessage *) 0)->MB); i++) {
        int hi = hex_value(text[2 * i]);
        int lo = hex_value(text[2 * i + 1]);
        if (hi < 0 || lo < 0) {
            return -1;
        }
        out[i] = (unsigned char) (hi << 4 | lo);
    }
    return 0;
}

// Decimal, optionally negative when allow_negative, nothing else, within
// [min, max].
static int parse_int(const char *text, long min, long max, int allow_negative, int *out) {
    if (!*text || (*text == '-' && !allow_negative) || *text == '+' || *text == ' ' || *text == '\t') {
        return 0;
    }
    char *end;
    long value = strtol(text, &end, 10);
    if (*end || value < min || value > max) {
        return 0;
    }
    *out = (int) value;
    return 1;
}

// The candidates in decodeCommB's loop order (comm_b_decoders).
static const struct {
    const char *name;
    CommBDecoderFn decode;
} candidates[] = {
    {"Empty", decodeEmptyResponse},
    {"BDS10", decodeBDS10},
    {"BDS20", decodeBDS20},
    {"BDS30", decodeBDS30},
    {"BDS17", decodeBDS17},
    {"BDS40", decodeBDS40},
    {"BDS50", decodeBDS50},
    {"BDS60", decodeBDS60},
    {"BDS44", decodeBDS44},
};

int main(void) {
    char *line = NULL;
    size_t capacity = 0;

    while (getline(&line, &capacity, stdin) >= 0) {
        trim(line);
        char *original = line;
        while (*original == ' ' || *original == '\t') {
            original++;
        }
        if (!*original) {
            continue;
        }

        char *copy = strdup(original);
        char *fields[7];
        int count = 0;
        char *saveptr;
        for (char *token = copy ? strtok_r(copy, " \t", &saveptr) : NULL; token; token = strtok_r(NULL, " \t", &saveptr)) {
            if (count == 7) {
                count++;
                break;
            }
            fields[count++] = token;
        }

        unsigned char mb[sizeof(((struct modesMessage *) 0)->MB)];
        int dr;
        int corrected;
        int alt_valid;
        int alt;
        int unit;
        if (count != 6 || parse_mb(fields[0], mb) || !parse_int(fields[1], 0, 31, 0, &dr)
            || !parse_int(fields[2], 0, INT_MAX, 0, &corrected) || !parse_int(fields[3], 0, 1, 0, &alt_valid)
            || !parse_int(fields[4], INT_MIN, INT_MAX, 1, &alt) || !parse_int(fields[5], 0, 1, 0, &unit)) {
            printf("error %s\n", original);
            free(copy);
            continue;
        }
        free(copy);

        struct modesMessage mm;
        memset(&mm, 0, sizeof(mm));
        mm.msgtype = 20;
        memcpy(&mm.msg[4], mb, sizeof(mb));
        memcpy(mm.MB, mb, sizeof(mb));
        mm.DR = (unsigned) dr;
        mm.correctedbits = corrected;
        mm.baro_alt_valid = alt_valid;
        mm.baro_alt = alt;
        mm.baro_alt_unit = unit ? UNIT_METERS : UNIT_FEET;

        printf("mb ");
        for (size_t i = 0; i < sizeof(mb); i++) {
            printf("%02x", mb[i]);
        }
        printf("\n");

        // Scores are printed whether or not decodeCommB's DR / corrected-bits
        // gate lets it run. Each probe gets its own copy of the message.
        int scores[sizeof(candidates) / sizeof(candidates[0])];
        for (size_t i = 0; i < sizeof(candidates) / sizeof(candidates[0]); i++) {
            struct modesMessage probe = mm;
            scores[i] = candidates[i].decode(&probe, false);
        }

        decodeCommB(&mm);

        printf("format %d\n", (int) mm.commb_format);
        for (size_t i = 0; i < sizeof(candidates) / sizeof(candidates[0]); i++) {
            printf("score %s %d\n", candidates[i].name, scores[i]);
        }
        dump_message(&mm);
        printf("\n");
    }

    free(line);
    return 0;
}
