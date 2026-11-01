// Copyright (C) 2026 Fred Clausen
// SPDX-License-Identifier: GPL-3.0-or-later
//
// This module reproduces the observable behaviour and the algorithm of
// glibc's `getopt_long` (`posix/getopt.c`, `_getopt_internal_r`,
// `process_long_option`, and `exchange`; GNU Lesser General Public License
// version 2.1 or later), as readsb's `argp.c` calls it:
// `getopt_long(argc, argv, "", long_opts, &long_index)`.

//! `getopt_long` with an empty option string, over an owned argument
//! vector.
//!
//! readsb parses its command line by calling glibc's `getopt_long` with the
//! option string `""` and a `long_opts` array built from every named row of
//! the option table in table order (hidden rows and the duplicate
//! `beast-serial` rows included), each with `val` set to its row index.
//! This module reproduces that call, including the part that is visible
//! outside the parser: glibc permutes `argv` in place, and readsb prints the
//! permuted vector on a failing run (`invoked by:`).
//!
//! Because the option string is empty there are no short options: any
//! element beginning with a single `-` (other than `-` itself) reports its
//! characters one by one as `invalid option`, as glibc does when called
//! repeatedly. The caller (`argp_parse`) stops at the first error, so only
//! the first is ever seen in practice.

use crate::console::Console;
use crate::table::OptionRow;

/// How [`Getopt`] treats non-option arguments.
///
/// glibc selects the ordering from the environment: `POSIXLY_CORRECT`
/// present means [`Ordering::RequireOrder`]. The caller decides, from its
/// injected environment; this module never reads the process environment.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ordering {
    /// GNU's default: options may follow non-options, and `argv` is
    /// permuted so the options come first.
    Permute,
    /// POSIX's rule: scanning stops at the first non-option.
    RequireOrder,
}

/// What one call to [`Getopt::next`] produced.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GetoptEvent {
    /// A long option was recognised.
    Option {
        /// The index in the option table's rows of the matching row
        /// (`val` of the C `long_opts` entry).
        row: usize,
        /// The option's argument: the text after `=`, or the next element
        /// of `argv`. `None` for a row that takes no argument.
        arg: Option<Vec<u8>>,
    },
    /// The element was not a valid option. The diagnostic has already been
    /// written to the console's stderr channel (the `'?'` return of
    /// `getopt_long`).
    Error,
}

/// The state of one `getopt_long` scan: glibc's `optind`, `__first_nonopt`,
/// `__last_nonopt`, and `__nextchar`, over an owned `argv`.
#[derive(Debug, Clone)]
pub struct Getopt {
    argv: Vec<Vec<u8>>,
    ordering: Ordering,
    optind: usize,
    first_nonopt: usize,
    last_nonopt: usize,
    /// glibc's `__nextchar`: the element and byte offset of the next
    /// character of a short-option cluster, between calls.
    nextchar: Option<(usize, usize)>,
    last_arg_index: Option<usize>,
}

/// The result of looking a typed option name up in the table.
enum Lookup {
    Found(usize),
    Ambiguous(Vec<usize>),
    Unknown,
}

impl Getopt {
    /// A scan over `argv`, where `argv[0]` is the program name and the scan
    /// starts at `argv[1]` (`optind = 1`).
    #[must_use]
    pub const fn new(argv: Vec<Vec<u8>>, ordering: Ordering) -> Self {
        Self {
            argv,
            ordering,
            optind: 1,
            first_nonopt: 1,
            last_nonopt: 1,
            nextchar: None,
            last_arg_index: None,
        }
    }

    /// glibc's `optind`: the index of the next element to scan. After
    /// [`Getopt::next`] returns `None`, the index of the first positional.
    #[must_use]
    pub const fn optind(&self) -> usize {
        self.optind
    }

    /// The argument vector, as permuted so far. `argv[0]` is the program
    /// name; this is what readsb's `invoked by:` line prints.
    #[must_use]
    pub fn argv(&self) -> &[Vec<u8>] {
        &self.argv
    }

    /// The argument vector, mutably, for the one option (`--filter-DF`) that
    /// edits its own argument in place. Elements must not be added or
    /// removed, and the scan's indices are not adjusted for edits.
    pub fn argv_mut(&mut self) -> &mut [Vec<u8>] {
        &mut self.argv
    }

    /// The `argv` index of the element the argument of the option last
    /// returned by [`Getopt::next`] came from: the element holding
    /// `--name=value`, or the element after `--name`. `None` when that
    /// option took no argument, or the last call returned no option.
    ///
    /// The index is valid until the next call to [`Getopt::next`], which may
    /// permute `argv`.
    #[must_use]
    pub const fn last_arg_index(&self) -> Option<usize> {
        self.last_arg_index
    }

    /// The elements from `optind` on: after [`Getopt::next`] has returned
    /// `None`, the positional arguments.
    #[must_use]
    pub fn remaining(&self) -> &[Vec<u8>] {
        self.argv.get(self.optind..).unwrap_or_default()
    }

    /// The program name, `argv[0]`, empty when `argv` is.
    #[must_use]
    pub fn argv0(&self) -> &[u8] {
        self.argv.first().map_or(&[], Vec::as_slice)
    }

    /// Scans the next option (`getopt_long(argc, argv, "", long_opts, ...)`
    /// with `long_opts` built from the named rows of `rows`).
    ///
    /// Returns `None` where `getopt_long` returns `-1`: the elements are
    /// exhausted, `--` was reached, or, with [`Ordering::RequireOrder`], a
    /// non-option was reached. A `'?'` return is [`GetoptEvent::Error`],
    /// after its diagnostic has been written to `console`.
    pub fn next(&mut self, rows: &[OptionRow], console: &mut dyn Console) -> Option<GetoptEvent> {
        self.last_arg_index = None;
        if self.argv.is_empty() {
            return None;
        }

        if let Some((index, offset)) = self.nextchar
            && self
                .argv
                .get(index)
                .is_some_and(|element| offset < element.len())
        {
            return Some(self.short_option(console));
        }
        self.nextchar = None;

        let argc = self.argv.len();
        self.last_nonopt = self.last_nonopt.min(self.optind);
        self.first_nonopt = self.first_nonopt.min(self.optind);

        if self.ordering == Ordering::Permute {
            // Exchange the options just processed with the non-options
            // skipped before them, so the options come first.
            if self.first_nonopt != self.last_nonopt && self.last_nonopt != self.optind {
                self.exchange();
            } else if self.last_nonopt != self.optind {
                self.first_nonopt = self.optind;
            }
            // Skip further non-options, extending the skipped range.
            while self.optind < argc && self.is_non_option(self.optind) {
                self.optind += 1;
            }
            self.last_nonopt = self.optind;
        }

        // `--` ends the options: skip it like an option (exchanging it with
        // the non-options before it), then treat everything else as a
        // non-option.
        if self.optind != argc && self.argv.get(self.optind).is_some_and(|e| e == b"--") {
            self.optind += 1;
            if self.first_nonopt != self.last_nonopt && self.last_nonopt != self.optind {
                self.exchange();
            } else if self.first_nonopt == self.last_nonopt {
                self.first_nonopt = self.optind;
            }
            self.last_nonopt = argc;
            self.optind = argc;
        }

        // Out of elements: back over the non-options skipped and permuted,
        // so the caller finds them at `optind`.
        if self.optind == argc {
            if self.first_nonopt != self.last_nonopt {
                self.optind = self.first_nonopt;
            }
            return None;
        }

        // Only `RequireOrder` can still be looking at a non-option here:
        // `Permute` skipped them all above. glibc's third ordering, which
        // would return the non-option as an argument, is not reachable.
        if self.is_non_option(self.optind) {
            return None;
        }

        let is_long = self
            .argv
            .get(self.optind)
            .is_some_and(|element| element.get(1) == Some(&b'-'));
        if is_long {
            self.nextchar = Some((self.optind, 2));
            Some(self.long_option(rows, console))
        } else {
            self.nextchar = Some((self.optind, 1));
            Some(self.short_option(console))
        }
    }

    /// glibc's `NONOPTION_P`: an element that is not `-x...`, or is `-`.
    fn is_non_option(&self, index: usize) -> bool {
        self.argv
            .get(index)
            .is_some_and(|element| element.first() != Some(&b'-') || element.len() == 1)
    }

    /// glibc's `exchange`: swaps the block `[first_nonopt, last_nonopt)` of
    /// skipped non-options with the block `[last_nonopt, optind)` of options
    /// processed since, preserving the order inside each block.
    fn exchange(&mut self) {
        let mut bottom = self.first_nonopt;
        let middle = self.last_nonopt;
        let mut top = self.optind;

        while top > middle && middle > bottom {
            if top - middle > middle - bottom {
                // The bottom segment is the short one: swap it with the top
                // part of the top segment.
                let len = middle - bottom;
                for i in 0..len {
                    self.swap(bottom + i, top - len + i);
                }
                top -= len;
            } else {
                // The top segment is the short one: swap it with the bottom
                // part of the bottom segment.
                let len = top - middle;
                for i in 0..len {
                    self.swap(bottom + i, middle + i);
                }
                bottom += len;
            }
        }

        self.first_nonopt += self.optind - self.last_nonopt;
        self.last_nonopt = self.optind;
    }

    /// Swaps two elements of `argv`; out-of-range indices are ignored (they
    /// cannot occur while the scan's invariants hold).
    fn swap(&mut self, a: usize, b: usize) {
        let len = self.argv.len();
        if a < len && b < len {
            self.argv.swap(a, b);
        }
    }

    /// Writes `<argv0>: <parts...>` to the console's stderr channel.
    fn diagnostic(&self, console: &mut dyn Console, parts: &[&[u8]]) {
        let mut line = Vec::new();
        line.extend_from_slice(self.argv0());
        line.extend_from_slice(b": ");
        for part in parts {
            line.extend_from_slice(part);
        }
        console.err(&line);
    }

    /// glibc's handling of the next character of a `-x...` cluster. The
    /// option string is empty, so every character is invalid.
    fn short_option(&mut self, console: &mut dyn Console) -> GetoptEvent {
        let Some((index, offset)) = self.nextchar else {
            return GetoptEvent::Error;
        };
        let byte = self
            .argv
            .get(index)
            .and_then(|element| element.get(offset))
            .copied();
        let next_offset = offset + 1;
        let cluster_done = self
            .argv
            .get(index)
            .is_none_or(|element| next_offset >= element.len());
        self.nextchar = Some((index, next_offset));
        // glibc advances `optind` when it starts on the last character.
        if cluster_done {
            self.optind += 1;
        }
        if let Some(byte) = byte {
            self.diagnostic(console, &[b"invalid option -- '", &[byte], b"'\n"]);
        }
        GetoptEvent::Error
    }

    /// Looks `typed` (the text between `--` and any `=`) up in `rows`:
    /// an exact name wins, otherwise every row whose name it prefixes.
    fn lookup(rows: &[OptionRow], typed: &[u8]) -> Lookup {
        let named = || {
            rows.iter()
                .enumerate()
                .filter_map(|(index, row)| Some((index, row.name?.as_bytes())))
        };
        if let Some((index, _)) = named().find(|(_, name)| *name == typed) {
            return Lookup::Found(index);
        }
        let candidates: Vec<usize> = named()
            .filter(|(_, name)| name.starts_with(typed))
            .map(|(index, _)| index)
            .collect();
        // glibc calls a multi-match ambiguous unless `has_arg`, `flag` and
        // `val` all agree; `val` is the row index, so every pair differs
        // (the duplicate `beast-serial` rows included).
        match candidates.as_slice() {
            [] => Lookup::Unknown,
            [only] => Lookup::Found(*only),
            _ => Lookup::Ambiguous(candidates),
        }
    }

    /// glibc's `process_long_option` for the element at `optind`, whose
    /// text after `--` starts at `nextchar`.
    fn long_option(&mut self, rows: &[OptionRow], console: &mut dyn Console) -> GetoptEvent {
        let index = self.optind;
        let text: Vec<u8> = self
            .argv
            .get(index)
            .and_then(|element| element.get(2..))
            .unwrap_or_default()
            .to_vec();
        let equals = text.iter().position(|&byte| byte == b'=');
        let typed = text.get(..equals.unwrap_or(text.len())).unwrap_or_default();

        let row_index = match Self::lookup(rows, typed) {
            Lookup::Found(row_index) => row_index,
            Lookup::Ambiguous(candidates) => {
                let mut parts: Vec<&[u8]> =
                    vec![b"option '--", &text, b"' is ambiguous; possibilities:"];
                for candidate in &candidates {
                    if let Some(name) = rows.get(*candidate).and_then(|row| row.name) {
                        parts.push(b" '--");
                        parts.push(name.as_bytes());
                        parts.push(b"'");
                    }
                }
                parts.push(b"\n");
                self.diagnostic(console, &parts);
                self.nextchar = None;
                self.optind += 1;
                return GetoptEvent::Error;
            }
            Lookup::Unknown => {
                self.diagnostic(console, &[b"unrecognized option '--", &text, b"'\n"]);
                self.nextchar = None;
                self.optind += 1;
                return GetoptEvent::Error;
            }
        };

        let Some(row) = rows.get(row_index) else {
            return GetoptEvent::Error;
        };
        let name = row.name.unwrap_or_default().as_bytes();
        let takes_argument = row.arg.is_some();

        self.optind += 1;
        self.nextchar = None;
        let mut arg = None;
        if let Some(equals) = equals {
            if takes_argument {
                arg = Some(text.get(equals + 1..).unwrap_or_default().to_vec());
                self.last_arg_index = Some(index);
            } else {
                self.diagnostic(
                    console,
                    &[b"option '--", name, b"' doesn't allow an argument\n"],
                );
                return GetoptEvent::Error;
            }
        } else if takes_argument {
            if let Some(next) = self.argv.get(self.optind) {
                arg = Some(next.clone());
                self.last_arg_index = Some(self.optind);
                self.optind += 1;
            } else {
                self.diagnostic(console, &[b"option '--", name, b"' requires an argument\n"]);
                return GetoptEvent::Error;
            }
        }
        GetoptEvent::Option {
            row: row_index,
            arg,
        }
    }
}
