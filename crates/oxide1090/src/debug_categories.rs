// Copyright (C) 2026 Fred Clausen
// SPDX-License-Identifier: GPL-3.0-or-later

//! Which `oxide1090-log` categories a parsed command line turns on.
//!
//! readsb's `--debug` letters each set one `Modes.debug_*` field; [`oxide1090_cli::DebugConfig`]
//! keeps those fields, and `oxide1090-log` gates its output on [`Category`]s named after the same
//! letters. [`LETTER_FIELDS`] is the join: the letter, and the field that letter sets.

use oxide1090_cli::DebugConfig;
use oxide1090_log::Category;

/// Reads the one [`DebugConfig`] field a `--debug` letter sets.
type FieldReader = fn(&DebugConfig) -> bool;

/// A `--debug` letter and the [`DebugConfig`] field it sets (`parse_opt`'s `OptDebug`, `readsb.c`).
///
/// `v` is absent: it sets `verbose`, which is not a category.
const LETTER_FIELDS: [(char, FieldReader); 28] = [
    ('n', |d| d.debug_net),
    ('N', |d| d.debug_nextra),
    ('P', |d| d.debug_cpr),
    ('R', |d| d.debug_receiver),
    ('S', |d| d.debug_speed_check),
    ('G', |d| d.debug_garbage),
    ('t', |d| d.debug_trace_alloc),
    ('T', |d| d.debug_trace_count),
    ('K', |d| d.debug_sample_counter),
    ('O', |d| d.debug_rough_receiver_location),
    ('U', |d| d.debug_db_json),
    ('A', |d| d.debug_acas),
    ('a', |d| d.debug_api),
    ('C', |d| d.debug_recent),
    ('s', |d| d.debug_squawk),
    ('p', |d| d.debug_ping),
    ('c', |d| d.debug_callsign),
    ('g', |d| d.debug_nogps),
    ('u', |d| d.debug_uuid),
    ('b', |d| d.debug_bogus),
    ('m', |d| d.debug_max_range),
    ('r', |d| d.debug_remove_stale_duration),
    ('X', |d| d.debug_receiver_range_limit),
    ('Y', |d| d.debug_yeet),
    ('7', |d| d.debug_7700),
    ('D', |d| d.debug_send_uuid),
    ('d', |d| d.debug_no_discard),
    ('y', |d| d.debug_position_timing),
];

/// The categories whose `--debug` letter was given, in letter-table order.
pub(crate) fn enabled(debug: &DebugConfig) -> impl Iterator<Item = Category> + '_ {
    LETTER_FIELDS
        .iter()
        .filter(|(_, is_set)| is_set(debug))
        .filter_map(|(letter, _)| Category::from_debug_letter(*letter))
}

#[cfg(test)]
mod tests {
    use super::{LETTER_FIELDS, enabled};
    use oxide1090_cli::{
        BufferConsole, CommandLine, Config, DebugConfig, HostLimits, ParseEnv, Personality,
        parse_command_line,
    };
    use oxide1090_log::Category;

    fn parse_debug(letters: &str) -> DebugConfig {
        let argv = vec![
            b"readsb".to_vec(),
            format!("--debug={letters}").into_bytes(),
        ];
        let outcome = parse_command_line(
            argv,
            &HostLimits::from_proc(None, None),
            &ParseEnv::from_process(),
            &mut BufferConsole::default(),
        );
        let CommandLine::Parsed(config) = outcome else {
            panic!("--debug={letters} did not parse");
        };
        config.debug
    }

    #[test]
    fn no_letters_enable_no_categories() {
        let debug = Config::defaults(
            Personality::Readsb,
            &HostLimits::from_proc(None, None),
            &mut BufferConsole::default(),
        )
        .debug;
        assert_eq!(enabled(&debug).count(), 0);
    }

    #[test]
    fn every_letter_enables_exactly_its_own_category() {
        for (letter, _) in LETTER_FIELDS {
            let debug = parse_debug(&letter.to_string());
            let expected = Category::from_debug_letter(letter);
            assert!(expected.is_some(), "{letter} has no category");
            assert_eq!(
                enabled(&debug).map(Some).collect::<Vec<_>>(),
                vec![expected],
                "--debug={letter}"
            );
        }
    }

    #[test]
    fn the_table_covers_every_letter_the_log_crate_knows() {
        for letter in (0..=127_u8).map(char::from) {
            let in_table = LETTER_FIELDS.iter().any(|(l, _)| *l == letter);
            assert_eq!(
                in_table,
                Category::from_debug_letter(letter).is_some(),
                "{letter}"
            );
        }
    }

    #[test]
    fn several_letters_enable_several_categories() {
        let debug = parse_debug("nPb");
        assert_eq!(
            enabled(&debug).collect::<Vec<_>>(),
            [Category::Net, Category::Cpr, Category::Bogus]
        );
    }

    #[test]
    fn verbose_and_unknown_letters_enable_nothing() {
        let debug = parse_debug("vZ");
        assert!(debug.verbose);
        assert_eq!(enabled(&debug).count(), 0);
    }
}
