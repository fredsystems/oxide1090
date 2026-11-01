// Copyright (C) 2026 Fred Clausen
// SPDX-License-Identifier: GPL-3.0-or-later

// cpr_sweep: evaluates readsb's real CPR decoders (decodeCPRairborne,
// decodeCPRsurface, decodeCPRrelative) on requests read from stdin. See
// README.md for the request grammar and response format.
//
// This program links readsb code (cpr.o from libreadsb.a) and is therefore
// GPL-3.0-or-later like readsb itself. cpr.c uses no global state, so no stubs
// are needed.

#include "cpr.h"

#include <limits.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#define MAX_FIELDS 8

// Splits text in place on spaces and tabs; returns the token count (capped at
// MAX_FIELDS + 1 so an over-long line is detectable).
static int split(char *text, char **fields) {
    int count = 0;
    char *saveptr;
    for (char *token = strtok_r(text, " \t\r\n", &saveptr); token; token = strtok_r(NULL, " \t\r\n", &saveptr)) {
        if (count > MAX_FIELDS) {
            break;
        }
        fields[count++] = token;
    }
    return count;
}

static int parse_int(const char *text, int *out) {
    if (!*text) {
        return 0;
    }
    char *end;
    long value = strtol(text, &end, 10);
    if (*end || value < INT_MIN || value > INT_MAX) {
        return 0;
    }
    *out = (int) value;
    return 1;
}

static int parse_double(const char *text, double *out) {
    if (!*text) {
        return 0;
    }
    char *end;
    *out = strtod(text, &end);
    return !*end;
}

static void respond(int rc, double lat, double lon) {
    printf("%d %a %a\n", rc, lat, lon);
}

int main(void) {
    char *line = NULL;
    size_t capacity = 0;

    while (getline(&line, &capacity, stdin) >= 0) {
        char *hash = strchr(line, '#');
        if (hash) {
            *hash = '\0';
        }
        char *original = strdup(line);
        size_t len = original ? strlen(original) : 0;
        while (len && (original[len - 1] == '\n' || original[len - 1] == '\r' || original[len - 1] == ' ' || original[len - 1] == '\t')) {
            original[--len] = '\0';
        }

        char *fields[MAX_FIELDS + 1];
        int count = split(line, fields);
        if (count == 0) {
            free(original);
            continue;
        }

        int ok = 0;
        double lat = 0.0;
        double lon = 0.0;
        int rc = 0;
        int i[6];
        double d[2];

        if (!strcmp(fields[0], "airborne") && count == 6) {
            // airborne <even_lat> <even_lon> <odd_lat> <odd_lon> <fflag>
            ok = parse_int(fields[1], &i[0]) && parse_int(fields[2], &i[1]) && parse_int(fields[3], &i[2])
                && parse_int(fields[4], &i[3]) && parse_int(fields[5], &i[4]);
            if (ok) {
                rc = decodeCPRairborne(i[0], i[1], i[2], i[3], i[4], &lat, &lon);
            }
        } else if (!strcmp(fields[0], "surface") && count == 8) {
            // surface <reflat> <reflon> <even_lat> <even_lon> <odd_lat> <odd_lon> <fflag>
            ok = parse_double(fields[1], &d[0]) && parse_double(fields[2], &d[1]) && parse_int(fields[3], &i[0])
                && parse_int(fields[4], &i[1]) && parse_int(fields[5], &i[2]) && parse_int(fields[6], &i[3])
                && parse_int(fields[7], &i[4]);
            if (ok) {
                rc = decodeCPRsurface(d[0], d[1], i[0], i[1], i[2], i[3], i[4], &lat, &lon);
            }
        } else if (!strcmp(fields[0], "relative") && count == 7) {
            // relative <reflat> <reflon> <cprlat> <cprlon> <fflag> <surface>
            ok = parse_double(fields[1], &d[0]) && parse_double(fields[2], &d[1]) && parse_int(fields[3], &i[0])
                && parse_int(fields[4], &i[1]) && parse_int(fields[5], &i[2]) && parse_int(fields[6], &i[3]);
            if (ok) {
                rc = decodeCPRrelative(d[0], d[1], i[0], i[1], i[2], i[3], &lat, &lon);
            }
        }

        if (ok) {
            respond(rc, lat, lon);
        } else {
            printf("error %s\n", original ? original : "");
        }
        free(original);
    }

    free(line);
    return 0;
}
