// Copyright (C) 2026 Fred Clausen
// SPDX-License-Identifier: GPL-3.0-or-later

//! readsb's command-line surface: the option tables and the byte-exact
//! `--help` / `--usage` text generated from them.
//!
//! readsb parses its command line with its own `argp.c` shim, not glibc's
//! argp. The shim is driven by one table of options per personality
//! (`optionsReadsb` and `optionsViewadsb` in `help.h`), and `--help`,
//! `--usage`, and the `getopt_long` option array are all generated from that
//! table. This crate holds the table as data and reproduces the two
//! generators:
//!
//! - [`READSB_OPTIONS`] / [`VIEWADSB_OPTIONS`]: the default-build tables, as
//!   [`OptionRow`]s keyed by [`OptionKey`];
//! - [`Personality`]: which table applies, chosen from `argv[0]`, plus the
//!   program description each personality prints;
//! - [`render_help`] and [`render_usage`]: `argp_help` and `argp_usage`;
//! - [`VERSION_STRING`] and [`basename`].
//!
//! Nothing here parses an argument or touches a process: every function is
//! a pure transform from tables to bytes.
//!
//! # Examples
//!
//! ```
//! use oxide1090_cli::{Personality, basename, render_usage};
//!
//! let argv0 = b"/usr/bin/oxide1090-viewadsb";
//! let personality = Personality::from_argv0(argv0);
//! assert_eq!(personality, Personality::Viewadsb);
//!
//! let usage = render_usage(personality, basename(argv0));
//! assert!(usage.starts_with(b"Usage: oxide1090-viewadsb [--lat=<lat>] [--lon=<lon>]\n"));
//! ```

mod help;
mod key;
mod personality;
mod table;
mod usage;
mod version;

pub use help::render_help;
pub use key::OptionKey;
pub use personality::Personality;
pub use table::{OptionRow, READSB_OPTIONS, RowFlags, VIEWADSB_OPTIONS, argp_maxlen};
pub use usage::render_usage;
pub use version::{VERSION_STRING, basename};
