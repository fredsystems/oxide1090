// Copyright (C) 2026 Fred Clausen
// SPDX-License-Identifier: GPL-3.0-or-later

// decode_dump: runs readsb's real scoreModesMessage / decodeModesMessage /
// decodeModeAMessage over frames read from stdin and prints every leaf field
// of the resulting struct modesMessage. See README.md for the input grammar
// and output format.
//
// This program links readsb code (libreadsb.a, built from the pinned readsb
// sources) and is therefore GPL-3.0-or-later like readsb itself.
//
// Message setup mirrors the Beast network-input path, decodeBinMessage() in
// net_io.c: netGetMM() hands decode a zeroed struct modesMessage, the frame
// bytes are copied (zero-padded) into mm->msg, and `remote` and `timestamp`
// are set. receiverId, sysTimestamp, and signalLevel stay zero, as they do for
// netGetMM()'s message before the Beast path fills them in; none of them is
// read by decode. The pointer members (client, aircraft, messageBuffer) are
// not decode output and are not printed.
//
// Start-up mirrors readsb.c modesInit(): modesChecksumInit(Modes.nfix_crc),
// icaoFilterInit(), modeACInit(), icaoFilterAdd(Modes.show_only), with the
// defaults configSetDefaults() leaves behind (nfix_crc 1, fixDF 1, show_only
// BADDR). The CRC tables are built lazily just before the first frame, so a
// leading `!nfix` can choose their size; the filter is initialised up front so
// `!icao` and `!expire` work before the first frame.

#include "readsb.h"

#include <inttypes.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

_Static_assert(sizeof(struct modesMessage) == 600,
               "struct modesMessage changed: update decode_dump.c, commb_dump.c, and the Rust ModesMessage");

// libreadsb.a lacks readsb.o, which defines the global state.
struct _Modes Modes;

// Referenced from code in the archive (mode_s.c, json_out.c); only reached by
// paths this program never runs (shutdown requests, ACAS JSON output).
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

// Decimal, or hex with a 0x prefix, unsigned, nothing else.
static int parse_u64(const char *text, int base, unsigned long long *out) {
    if (!*text || *text == '-' || *text == '+' || *text == ' ' || *text == '\t') {
        return 0;
    }
    char *end;
    *out = strtoull(text, &end, base);
    return !*end;
}

static int parse_flag(const char *text, int *out) {
    if (!strcmp(text, "0")) {
        *out = 0;
        return 1;
    }
    if (!strcmp(text, "1")) {
        *out = 1;
        return 1;
    }
    return 0;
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

// Decodes the whole text as hex into out (at most max bytes); returns the byte
// count, or -1 when the text is empty, odd-length, too long, or not all hex.
static int parse_hex(const char *text, unsigned char *out, size_t max) {
    size_t len = strlen(text);
    if (!len || len % 2 || len / 2 > max) {
        return -1;
    }
    for (size_t i = 0; i < len / 2; i++) {
        int hi = hex_value(text[2 * i]);
        int lo = hex_value(text[2 * i + 1]);
        if (hi < 0 || lo < 0) {
            return -1;
        }
        out[i] = (unsigned char) (hi << 4 | lo);
    }
    return (int) (len / 2);
}

// Applies one directive line (without the leading '!'); returns 0 on success.
static int directive(char *text, int *remote, int64_t *timestamp, int *started) {
    char *saveptr;
    char *name = strtok_r(text, " \t", &saveptr);
    char *arg = strtok_r(NULL, " \t", &saveptr);
    char *extra = strtok_r(NULL, " \t", &saveptr);
    int flag;
    unsigned long long value;

    if (!name || extra) {
        return -1;
    }
    if (!strcmp(name, "expire")) {
        if (arg) {
            return -1;
        }
        icaoFilterExpire();
        return 0;
    }
    if (!arg) {
        return -1;
    }
    if (!strcmp(name, "nfix")) {
        if (*started || !parse_u64(arg, 10, &value) || value > 2) {
            return -1;
        }
        Modes.nfix_crc = (int) value;
    } else if (!strcmp(name, "fixdf")) {
        if (!parse_flag(arg, &flag)) {
            return -1;
        }
        Modes.fixDF = flag;
    } else if (!strcmp(name, "decode_all")) {
        if (!parse_flag(arg, &flag)) {
            return -1;
        }
        Modes.decode_all = flag;
    } else if (!strcmp(name, "verbatim")) {
        if (!parse_flag(arg, &flag)) {
            return -1;
        }
        Modes.net_verbatim = flag;
    } else if (!strcmp(name, "ingest")) {
        if (!parse_flag(arg, &flag)) {
            return -1;
        }
        Modes.netIngest = flag;
    } else if (!strcmp(name, "garbage")) {
        if (!parse_flag(arg, &flag)) {
            return -1;
        }
        // Only the pointer's NULL-ness matters to decode.
        Modes.garbage_ports = flag ? "1" : NULL;
    } else if (!strcmp(name, "remote")) {
        if (!parse_flag(arg, &flag)) {
            return -1;
        }
        *remote = flag;
    } else if (!strcmp(name, "timestamp")) {
        if (!parse_u64(arg, (arg[0] == '0' && (arg[1] == 'x' || arg[1] == 'X')) ? 16 : 10, &value)) {
            return -1;
        }
        *timestamp = (int64_t) value;
    } else if (!strcmp(name, "icao")) {
        if (!parse_u64(arg, 16, &value) || value > 0xffffffffULL) {
            return -1;
        }
        icaoFilterAdd((uint32_t) value);
    } else {
        return -1;
    }
    return 0;
}

static void print_frame_name(const char *text) {
    printf("frame ");
    for (const char *p = text; *p; p++) {
        putchar(*p >= 'A' && *p <= 'F' ? *p - 'A' + 'a' : *p);
    }
    printf("\n");
}

static void print_cpr_filtered(void) {
    printf("cpr_filtered=%llu\n\n", (unsigned long long) Modes.stats_current.cpr_filtered);
}

int main(void) {
    char *line = NULL;
    size_t capacity = 0;
    int started = 0;
    int remote = 0;
    int64_t timestamp = 0;

    Modes.nfix_crc = 1;
    Modes.fixDF = 1;
    Modes.show_only = BADDR;
    icaoFilterInit();
    modeACInit();
    icaoFilterAdd(Modes.show_only);

    while (getline(&line, &capacity, stdin) >= 0) {
        trim(line);
        char *text = line;
        while (*text == ' ' || *text == '\t') {
            text++;
        }
        if (!*text) {
            continue;
        }

        if (*text == '!') {
            // directive() tokenizes in place, so hand it a copy.
            char *copy = strdup(text + 1);
            if (!copy || directive(copy, &remote, &timestamp, &started)) {
                printf("error %s\n", text);
            }
            free(copy);
            continue;
        }

        unsigned char bytes[MODES_LONG_MSG_BYTES] = {0};
        int count = parse_hex(text, bytes, MODES_LONG_MSG_BYTES);
        if (count != MODEAC_MSG_BYTES && count != MODES_SHORT_MSG_BYTES && count != MODES_LONG_MSG_BYTES) {
            printf("error %s\n", text);
            continue;
        }

        if (!started) {
            modesChecksumInit(Modes.nfix_crc);
            started = 1;
        }

        struct modesMessage mm;
        memset(&mm, 0, sizeof(mm));
        memcpy(mm.msg, bytes, MODES_LONG_MSG_BYTES);
        mm.remote = (int8_t) remote;
        mm.timestamp = timestamp;

        print_frame_name(text);
        if (count == MODEAC_MSG_BYTES) {
            decodeModeAMessage(&mm, (mm.msg[0] << 8) | mm.msg[1]);
            printf("modeac\n");
        } else {
            mm.msgbits = count * 8;
            // Scoring may flip a bit of the first byte while it probes DF17;
            // give it a copy so the frame decode sees the bytes as received.
            unsigned char scratch[MODES_LONG_MSG_BYTES];
            memcpy(scratch, bytes, sizeof(scratch));
            int score = scoreModesMessage(scratch, mm.msgbits);
            int result = decodeModesMessage(&mm);
            printf("score %d\nresult %d\n", score, result);
        }
        dump_message(&mm);
        print_cpr_filtered();
    }

    free(line);
    return 0;
}
