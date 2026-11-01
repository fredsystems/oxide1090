// Copyright (C) 2026 Fred Clausen
// SPDX-License-Identifier: GPL-3.0-or-later

// cparse_oracle: evaluates the C library's number parsers on hex-encoded
// input, one request per stdin line. See README.md for the I/O contract.

#ifndef _GNU_SOURCE
#define _GNU_SOURCE
#endif

#include <errno.h>
#include <stddef.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

static int hex_digit(char c) {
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

// Decodes `hex` into a freshly allocated, NUL-terminated buffer. Returns NULL
// for odd length, a non-hex character, or a decoded NUL byte.
static char *decode_hex(const char *hex) {
    size_t len = strlen(hex);
    if (len % 2 != 0) {
        return NULL;
    }
    char *out = malloc(len / 2 + 1);
    if (!out) {
        return NULL;
    }
    for (size_t i = 0; i < len / 2; i++) {
        int hi = hex_digit(hex[2 * i]);
        int lo = hex_digit(hex[2 * i + 1]);
        if (hi < 0 || lo < 0 || (hi == 0 && lo == 0)) {
            free(out);
            return NULL;
        }
        out[i] = (char) (hi * 16 + lo);
    }
    out[len / 2] = '\0';
    return out;
}

// Parses a plain decimal int (optional leading '-'); returns 0 on failure.
static int parse_base(const char *text, int *base) {
    if (*text == '\0') {
        return 0;
    }
    char *end;
    errno = 0;
    long value = strtol(text, &end, 10);
    if (*end != '\0' || errno != 0 || value < -1000000 || value > 1000000) {
        return 0;
    }
    *base = (int) value;
    return 1;
}

static int evaluate(const char *func, int base, char *input) {
    char *end = input;
    if (!strcmp(func, "strtol")) {
        errno = 0;
        long value = strtol(input, &end, base);
        printf("%ld %td %d\n", value, end - input, errno);
    } else if (!strcmp(func, "strtoll")) {
        errno = 0;
        long long value = strtoll(input, &end, base);
        printf("%lld %td %d\n", value, end - input, errno);
    } else if (!strcmp(func, "strtoul")) {
        errno = 0;
        unsigned long value = strtoul(input, &end, base);
        printf("%lu %td %d\n", value, end - input, errno);
    } else if (!strcmp(func, "strtod")) {
        errno = 0;
        double value = strtod(input, &end);
        printf("%a %td %d\n", value, end - input, errno);
    } else if (!strcmp(func, "atoi")) {
        errno = 0;
        printf("%d\n", atoi(input));
    } else if (!strcmp(func, "atof")) {
        errno = 0;
        printf("%a\n", atof(input));
    } else {
        return 0;
    }
    return 1;
}

// Handles one line (without its newline). Prints exactly one output line.
static void handle_line(char *line) {
    char *func = line;
    char *space1 = strchr(func, ' ');
    if (!space1) {
        puts("error");
        return;
    }
    *space1 = '\0';
    char *base_text = space1 + 1;
    char *hex = strchr(base_text, ' ');
    if (hex) {
        *hex++ = '\0';
    } else {
        hex = base_text + strlen(base_text);
    }

    int base = 0;
    if (!parse_base(base_text, &base) || strchr(hex, ' ')) {
        puts("error");
        return;
    }
    char *input = decode_hex(hex);
    if (!input) {
        puts("error");
        return;
    }
    if (!evaluate(func, base, input)) {
        puts("error");
    }
    free(input);
}

int main(void) {
    char *line = NULL;
    size_t cap = 0;
    ssize_t len;
    while ((len = getline(&line, &cap, stdin)) >= 0) {
        if (len > 0 && line[len - 1] == '\n') {
            line[--len] = '\0';
        }
        if (len > 0 && line[len - 1] == '\r') {
            line[--len] = '\0';
        }
        handle_line(line);
        fflush(stdout);
    }
    free(line);
    return 0;
}
