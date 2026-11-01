// Copyright (C) 2026 Fred Clausen
// SPDX-License-Identifier: GPL-3.0-or-later
//
// Derived from readsb's `argp.c` (and, for the credits and bug address,
// `help.h`) at the parity commit 6a8287d7ad275fd3663918c74e6a7c2765b06a7e.
// The notices of the originals follow.
//
// argp.c:
//
//   file:        argp.c
//   description: minimal replacement for GNU Argp library
//   Copyright 2011 Peter Desnoyers, Northeastern University
//   Copyright 2022 Matthias Wirth
//
//   This file is free software; you can redistribute it and/or
//   modify it under the terms of the GNU Lesser General Public
//   License as published by the Free Software Foundation; either
//   version 2.1 of the License, or (at your option) any later version.
//
// help.h:
//
//   Part of readsb, a Mode-S/ADSB/TIS message decoder.
//
//   Copyright (c) 2019 Michael Wolf <michael@mictronics.de>
//
//   This file is free software: you can redistribute it and/or modify
//   it under the terms of the GNU General Public License as published by
//   the Free Software Foundation, either version 3 of the License, or
//   any later version.

//! `--usage`: `argp_usage` (`argp.c:53-75`).

use std::iter::repeat_n;

use crate::personality::Personality;
use crate::table::{RowFlags, argp_maxlen};

/// The column past which a line is wrapped is `WRAP_COLUMN - maxlen`
/// (`argp.c:66`).
const WRAP_COLUMN: usize = 78;

/// The `arg_doc` of the `struct argp` readsb builds: empty.
const ARG_DOC: &str = "";

/// Renders what `--usage` writes to stdout for `personality`, started as a
/// program whose `argv[0]` has basename `name`.
///
/// Each visible named row appends ` [--name[=arg]]`. After each one, if the
/// current line is longer than `78 - maxlen`, the line ends and the next
/// starts indented by the width of `Usage: <name>`. The output ends with a
/// space, `arg_doc` (empty), and a newline.
#[must_use]
pub fn render_usage(personality: Personality, name: &[u8]) -> Vec<u8> {
    let rows = personality.options();
    let maxlen = argp_maxlen(rows);

    let mut buf = Vec::new();
    buf.extend_from_slice(b"Usage: ");
    buf.extend_from_slice(name);
    let indent = buf.len();
    let mut line_start = 0;

    for row in rows {
        if row.flags == RowFlags::Hidden || row.name.is_none() {
            continue;
        }
        buf.extend_from_slice(b" [");
        row.push_spec(&mut buf);
        buf.push(b']');
        if buf.len().saturating_sub(line_start).saturating_add(maxlen) > WRAP_COLUMN {
            buf.push(b'\n');
            line_start = buf.len();
            buf.extend(repeat_n(b' ', indent));
        }
    }

    buf.push(b' ');
    buf.extend_from_slice(ARG_DOC.as_bytes());
    buf.push(b'\n');
    buf
}

#[cfg(test)]
mod tests {
    use super::render_usage;
    use crate::personality::Personality;

    fn lines(bytes: &[u8]) -> Vec<String> {
        String::from_utf8_lossy(bytes)
            .split('\n')
            .map(str::to_owned)
            .collect()
    }

    #[test]
    fn viewadsb_usage_wraps_after_the_option_that_crosses_the_limit() {
        let usage = render_usage(Personality::Viewadsb, b"viewadsb");
        let lines = lines(&usage);
        assert_eq!(
            lines.first().map(String::as_str),
            Some("Usage: viewadsb [--lat=<lat>] [--lon=<lon>] [--no-interactive]")
        );
        assert_eq!(
            lines.get(1).map(String::as_str),
            Some("                [--interactive-ttl=<sec>] [--modeac]")
        );
    }

    #[test]
    fn usage_ends_with_a_space_and_a_newline() {
        for personality in [Personality::Readsb, Personality::Viewadsb] {
            let usage = render_usage(personality, b"x");
            assert!(usage.ends_with(b" \n"));
        }
    }

    #[test]
    fn usage_omits_hidden_options_and_headers() {
        let usage =
            String::from_utf8_lossy(&render_usage(Personality::Readsb, b"readsb")).into_owned();
        for absent in [
            "aggressive",
            "[--mlat]",
            "dcfilter",
            "enable-biastee",
            "options:",
        ] {
            assert!(!usage.contains(absent), "{absent}");
        }
        assert!(usage.contains("[--forward-mlat]"));
        assert_eq!(usage.matches("[--beast-serial=<path>]").count(), 2);
    }

    #[test]
    fn continuation_lines_are_indented_to_the_width_of_the_usage_prefix() {
        let usage = render_usage(Personality::Readsb, b"a/b");
        let lines = lines(&usage);
        let prefix = format!("{}{}", " ".repeat("Usage: a/b".len()), " [--");
        for line in lines.iter().skip(1).take(lines.len().saturating_sub(2)) {
            assert!(line.starts_with(&prefix), "{line:?}");
        }
    }

    #[test]
    fn an_empty_program_name_still_indents_by_the_usage_prefix() {
        let usage = render_usage(Personality::Viewadsb, b"");
        let lines = lines(&usage);
        assert_eq!(
            lines.first().map(String::as_str),
            Some("Usage:  [--lat=<lat>] [--lon=<lon>] [--no-interactive]")
        );
        assert!(
            lines
                .get(1)
                .is_some_and(|line| line.starts_with("        [--"))
        );
    }
}
