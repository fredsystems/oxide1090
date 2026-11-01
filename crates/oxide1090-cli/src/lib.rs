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
//! The configuration the parser fills in is [`Config`]: one section per
//! subsystem, with readsb's C field names and types. [`Config::defaults`] is
//! `configSetDefaults`; it reads the host's open-file limit from
//! [`HostLimits`].
//!
//! The parser itself is [`Getopt`] (glibc's `getopt_long` with an empty
//! option string, permutation included) driven by [`argp_parse`] (readsb's
//! `argp.c` shim). Neither touches a process: output goes through a
//! [`Console`], and the environment's `POSIXLY_CORRECT` is supplied by the
//! caller as an [`Ordering`].
//!
//! What each option does to the [`Config`] is [`parse_opt`], readsb's `parse_opt`: it is handed to
//! [`argp_parse`] as the handler.
//!
//! The whole command line is [`parse_command_line`] (readsb's `parseCommandLine`: personality, the
//! parse, and the lines printed around it), followed by [`after_parse`] (`configAfterParse`: the
//! derived values, the checks, and the one exit it can take).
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

mod after_parse;
mod argp;
mod config;
mod console;
mod gain;
mod getopt;
mod handlers;
mod help;
mod host;
mod key;
mod parse_command_line;
mod personality;
mod table;
mod usage;
mod version;

pub use after_parse::{AfterParse, after_parse};
pub use argp::{ArgpOutcome, HandlerResult, argp_parse};
pub use config::{
    ApiConfig, BeastConfig, Config, CrcFixMode, DebugConfig, DecodeConfig, DeviceConfig,
    GlobeConfig, HostConfig, IfileConfig, IfileFormat, JsonConfig, NetConfig, NetConnector,
    ReceiverConfig, SdrType,
};
pub use console::{BufferConsole, Console};
pub use getopt::{Getopt, GetoptEvent, Ordering};
pub use handlers::parse_opt;
pub use help::render_help;
pub use host::{HostLimits, RlimitNofile};
pub use key::OptionKey;
pub use parse_command_line::{CommandLine, ParseEnv, PosixlyCorrect, parse_command_line};
pub use personality::Personality;
pub use table::{OptionRow, READSB_OPTIONS, RowFlags, VIEWADSB_OPTIONS, argp_maxlen};
pub use usage::render_usage;
pub use version::{VERSION_STRING, basename};
