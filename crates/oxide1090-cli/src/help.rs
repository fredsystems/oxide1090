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

//! `--help`: `argp_help` (`argp.c:26-51`).

use std::iter::repeat_n;

use crate::personality::Personality;
use crate::table::{RowFlags, argp_maxlen};

/// `argp_program_credits` (`help.h:26-32`). The last line has no newline of
/// its own: the `Credits:` block adds one.
const CREDITS: &str = "antirez (original dump1090) \nMalcom Robb (work on his dump1090 fork)\nmutability (forked to dump1090-mutability and further to dump1090-fa)\nMictronics (readsb as a fork of dump1090-fa)\nwiedehopf (this fork of Mictronics readsb)";

/// `argp_program_bug_address` (`help.h:25`).
const BUG_ADDRESS: &str = "Matthias Wirth <matthias.wirth@gmail.com>";

/// The `arg_doc` of the `struct argp` readsb builds: empty.
const ARG_DOC: &str = "";

/// Renders what `--help` writes to stdout for `personality`, started as a
/// program whose `argv[0]` has basename `name`.
///
/// Rows print as `"  "`, the `--name[=arg]` text padded to `maxlen + 8`,
/// and the doc, with no wrapping. A header or doc row prints as a blank line
/// followed by its text; a hidden row is skipped. The synthesised `--help`
/// and `--usage` rows, the credits, and the bug address follow. The row text
/// is printed raw, so a doc ending in a newline yields an extra blank line.
#[must_use]
pub fn render_help(personality: Personality, name: &[u8]) -> Vec<u8> {
    let rows = personality.options();
    let maxlen = argp_maxlen(rows);
    let option_width = maxlen.saturating_add(8);
    let synthetic_width = maxlen.saturating_add(6);

    let mut out = Vec::new();
    out.extend_from_slice(b"Usage: ");
    out.extend_from_slice(name);
    out.extend_from_slice(b" [OPTIONS...] ");
    out.extend_from_slice(ARG_DOC.as_bytes());
    out.push(b'\n');
    out.extend_from_slice(personality.prog_doc().as_bytes());
    out.extend_from_slice(b"\n\n");

    for row in rows {
        if row.flags == RowFlags::Hidden {
            continue;
        }
        let doc = row.doc.unwrap_or_default().as_bytes();
        if row.name.is_none() {
            out.push(b'\n');
        } else {
            out.extend_from_slice(b"  ");
            let start = out.len();
            row.push_spec(&mut out);
            let written = out.len().saturating_sub(start);
            out.extend(repeat_n(b' ', option_width.saturating_sub(written)));
        }
        out.extend_from_slice(doc);
        out.push(b'\n');
    }

    for (flag, doc) in [
        ("help", "Give this help list"),
        ("usage", "Give a short usage message"),
    ] {
        out.extend_from_slice(b"  --");
        out.extend_from_slice(flag.as_bytes());
        out.extend(repeat_n(b' ', synthetic_width.saturating_sub(flag.len())));
        out.extend_from_slice(doc.as_bytes());
        out.push(b'\n');
    }

    out.extend_from_slice(b"\nCredits:\n");
    out.extend_from_slice(CREDITS.as_bytes());
    out.extend_from_slice(b"\n\nReport bugs to ");
    out.extend_from_slice(BUG_ADDRESS.as_bytes());
    out.push(b'\n');
    out
}

#[cfg(test)]
mod tests {
    use super::render_help;
    use crate::personality::Personality;

    fn lines(bytes: &[u8]) -> Vec<String> {
        String::from_utf8_lossy(bytes)
            .split('\n')
            .map(str::to_owned)
            .collect()
    }

    #[test]
    fn help_starts_with_the_usage_line_and_the_program_description() {
        let help = render_help(Personality::Readsb, b"readsb");
        let expected = format!(
            "Usage: readsb [OPTIONS...] \n{}\n\n\nGeneral options:\n  --lat=<lat>",
            Personality::Readsb.prog_doc()
        );
        assert!(help.starts_with(expected.as_bytes()));
    }

    #[test]
    fn option_docs_start_in_the_same_column() {
        let help = render_help(Personality::Readsb, b"readsb");
        let lines = lines(&help);
        let lat = lines
            .iter()
            .find(|line| line.starts_with("  --lat="))
            .unwrap();
        let usage = lines
            .iter()
            .find(|line| line.starts_with("  --usage"))
            .unwrap();
        assert_eq!(lat.find("Reference/receiver"), Some(65));
        assert_eq!(usage.find("Give a short"), Some(65));
        let viewer = lines_of(Personality::Viewadsb);
        let lat = viewer
            .iter()
            .find(|line| line.starts_with("  --lat="))
            .unwrap();
        assert_eq!(lat.find("Reference/receiver"), Some(44));
    }

    fn lines_of(personality: Personality) -> Vec<String> {
        lines(&render_help(personality, b"viewadsb"))
    }

    #[test]
    fn hidden_rows_are_not_listed() {
        let help =
            String::from_utf8_lossy(&render_help(Personality::Readsb, b"readsb")).into_owned();
        for hidden in ["--aggressive", "--mlat ", "--dcfilter", "--enable-biastee"] {
            assert!(!help.contains(hidden), "{hidden}");
        }
        assert!(help.contains("--forward-mlat "));
    }

    #[test]
    fn a_doc_ending_in_a_newline_yields_a_blank_line() {
        let lines = lines_of(Personality::Readsb);
        let at = lines
            .iter()
            .position(|line| line.contains("write-binCraft-old"))
            .unwrap();
        assert_eq!(lines.get(at + 1).map(String::as_str), Some(""));
        assert!(
            lines
                .get(at + 2)
                .is_some_and(|line| line.starts_with("  --json-reliable"))
        );
    }

    #[test]
    fn help_ends_with_the_synthesised_rows_credits_and_bug_address() {
        let help = render_help(Personality::Viewadsb, b"viewadsb");
        let text = String::from_utf8_lossy(&help).into_owned();
        let tail = text.split("\nHelp options:\n").nth(1).unwrap();
        let expected = format!(
            "  --help{}Give this help list\n  --usage{}Give a short usage message\n\nCredits:\nantirez (original dump1090) \nMalcom Robb (work on his dump1090 fork)\nmutability (forked to dump1090-mutability and further to dump1090-fa)\nMictronics (readsb as a fork of dump1090-fa)\nwiedehopf (this fork of Mictronics readsb)\n\nReport bugs to Matthias Wirth <matthias.wirth@gmail.com>\n",
            " ".repeat(34 + 6 - 4),
            " ".repeat(34 + 6 - 5),
        );
        assert_eq!(tail, expected);
    }

    #[test]
    fn the_program_name_is_printed_as_given() {
        assert!(render_help(Personality::Readsb, b"").starts_with(b"Usage:  [OPTIONS...] \n"));
        assert!(
            render_help(Personality::Viewadsb, b"oxide1090-viewadsb")
                .starts_with(b"Usage: oxide1090-viewadsb [OPTIONS...] \nvieadsb ")
        );
    }

    #[test]
    fn the_gns_doc_row_prints_like_a_header() {
        let lines = lines_of(Personality::Readsb);
        let at = lines
            .iter()
            .position(|line| line.starts_with("GNS HULC options"))
            .unwrap();
        assert_eq!(lines.get(at - 1).map(String::as_str), Some(""));
        assert_eq!(lines.get(at + 1).map(String::as_str), Some(""));
        assert_eq!(
            lines.get(at + 2).map(String::as_str),
            Some("Beast binary and HULC protocol input with hardware handshake enabled.")
        );
    }
}
