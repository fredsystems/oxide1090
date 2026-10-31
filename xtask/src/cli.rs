// Copyright (C) 2026 Fred Clausen
// SPDX-License-Identifier: GPL-3.0-or-later

//! Hand-rolled subcommand parsing: no `clap`, just string comparisons
//! against a small table of names and aliases.

/// One `cargo xtask` subcommand. See `plan::plan` for what each one runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Subcommand {
    /// `cargo build --workspace --all-targets --all-features`.
    Build,
    /// `cargo clippy --workspace --all-targets --all-features -- -D warnings`.
    Check,
    /// `cargo clippy --workspace --all-targets -- -D warnings`.
    CheckDefault,
    /// `cargo fmt --all --check`.
    FmtCheck,
    /// `cargo fmt --all`.
    Fmt,
    /// `typos`.
    Typos,
    /// `markdownlint-cli2 "**/*.md" "!target"`.
    Markdown,
    /// `check`, `fmt-check`, `typos`, `markdown`, in order.
    Lint,
    /// `cargo nextest run` (all features), then `cargo test --doc` (all
    /// features).
    Test,
    /// The same two commands as `test`, without `--all-features`.
    TestDefault,
    /// `cargo deny --locked check`.
    Deny,
    /// `cargo-machete`.
    Machete,
    /// `cargo bench --workspace --no-run`.
    BenchCompile,
    /// `test`, then `machete`.
    Pc,
    /// The full CI sequence: `lint`, `deny`, `machete`, `build`, `test`,
    /// `bench-compile`, `check-default`, `test-default`.
    Ci,
}

/// One row of the subcommand table: a canonical name, its aliases, and the
/// [`Subcommand`] they resolve to.
struct Entry {
    subcommand: Subcommand,
    name: &'static str,
    aliases: &'static [&'static str],
}

/// Every subcommand this binary understands, in the order `--help` lists
/// them. This is the single source of truth for parsing and usage text.
const TABLE: &[Entry] = &[
    Entry {
        subcommand: Subcommand::Build,
        name: "build",
        aliases: &["b"],
    },
    Entry {
        subcommand: Subcommand::Check,
        name: "check",
        aliases: &["c"],
    },
    Entry {
        subcommand: Subcommand::CheckDefault,
        name: "check-default",
        aliases: &["cdf"],
    },
    Entry {
        subcommand: Subcommand::FmtCheck,
        name: "fmt-check",
        aliases: &["fc"],
    },
    Entry {
        subcommand: Subcommand::Fmt,
        name: "fmt",
        aliases: &["f"],
    },
    Entry {
        subcommand: Subcommand::Typos,
        name: "typos",
        aliases: &["ty"],
    },
    Entry {
        subcommand: Subcommand::Markdown,
        name: "markdown",
        aliases: &["md"],
    },
    Entry {
        subcommand: Subcommand::Lint,
        name: "lint",
        aliases: &["l"],
    },
    Entry {
        subcommand: Subcommand::Test,
        name: "test",
        aliases: &["t"],
    },
    Entry {
        subcommand: Subcommand::TestDefault,
        name: "test-default",
        aliases: &["tdf"],
    },
    Entry {
        subcommand: Subcommand::Deny,
        name: "deny",
        aliases: &["d"],
    },
    Entry {
        subcommand: Subcommand::Machete,
        name: "machete",
        aliases: &["m"],
    },
    Entry {
        subcommand: Subcommand::BenchCompile,
        name: "bench-compile",
        aliases: &["bc"],
    },
    Entry {
        subcommand: Subcommand::Pc,
        name: "pc",
        aliases: &[],
    },
    Entry {
        subcommand: Subcommand::Ci,
        name: "ci",
        aliases: &[],
    },
];

/// The result of parsing `cargo xtask`'s process arguments.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum ParseOutcome {
    /// `--help`, `-h`, or `help`: print usage to stdout, exit 0.
    Help,
    /// No arguments at all: print usage to stderr, exit 2.
    NoArgs,
    /// The first argument is not a known subcommand name or alias.
    Unknown(String),
    /// A recognised subcommand was followed by further arguments.
    ExtraArgs(String),
    /// A single, recognised subcommand with no trailing arguments.
    Run(Subcommand),
}

/// Parse `cargo xtask`'s arguments (excluding the program name) into a
/// [`ParseOutcome`].
#[must_use]
pub(crate) fn parse(args: &[String]) -> ParseOutcome {
    let Some(first) = args.first() else {
        return ParseOutcome::NoArgs;
    };
    if first == "--help" || first == "-h" || first == "help" {
        return ParseOutcome::Help;
    }
    let Some(subcommand) = resolve(first) else {
        return ParseOutcome::Unknown(first.clone());
    };
    if args.len() > 1 {
        return ParseOutcome::ExtraArgs(first.clone());
    }
    ParseOutcome::Run(subcommand)
}

/// Look up a single token against [`TABLE`]'s names and aliases.
#[must_use]
fn resolve(token: &str) -> Option<Subcommand> {
    TABLE
        .iter()
        .find(|entry| entry.name == token || entry.aliases.contains(&token))
        .map(|entry| entry.subcommand)
}

/// Every subcommand's canonical name paired with its aliases, in `--help`
/// order. Used by [`crate::help`] to render usage text; kept out of that
/// module so `cli` stays the single source of truth for the subcommand list.
pub(crate) fn names_and_aliases() -> impl Iterator<Item = (&'static str, &'static [&'static str])> {
    TABLE.iter().map(|entry| (entry.name, entry.aliases))
}

/// The single diagnostic line [`crate::main`] logs for
/// [`ParseOutcome::NoArgs`], before the usage text.
#[must_use]
pub(crate) const fn no_args_message() -> &'static str {
    "no subcommand given"
}

/// The single diagnostic line [`crate::main`] logs for
/// [`ParseOutcome::Unknown`], before the usage text.
#[must_use]
pub(crate) fn unknown_subcommand_message(token: &str) -> String {
    format!("unknown subcommand `{token}`")
}

/// The single diagnostic line [`crate::main`] logs for
/// [`ParseOutcome::ExtraArgs`], before the usage text.
#[must_use]
pub(crate) fn extra_args_message(token: &str) -> String {
    format!("unexpected argument(s) after `{token}`")
}

#[cfg(test)]
mod tests {
    use super::{ParseOutcome, Subcommand, TABLE, parse, resolve};

    #[test]
    fn every_name_and_alias_resolves_to_its_subcommand() {
        let expectations: &[(&str, Subcommand)] = &[
            ("build", Subcommand::Build),
            ("b", Subcommand::Build),
            ("check", Subcommand::Check),
            ("c", Subcommand::Check),
            ("check-default", Subcommand::CheckDefault),
            ("cdf", Subcommand::CheckDefault),
            ("fmt-check", Subcommand::FmtCheck),
            ("fc", Subcommand::FmtCheck),
            ("fmt", Subcommand::Fmt),
            ("f", Subcommand::Fmt),
            ("typos", Subcommand::Typos),
            ("ty", Subcommand::Typos),
            ("markdown", Subcommand::Markdown),
            ("md", Subcommand::Markdown),
            ("lint", Subcommand::Lint),
            ("l", Subcommand::Lint),
            ("test", Subcommand::Test),
            ("t", Subcommand::Test),
            ("test-default", Subcommand::TestDefault),
            ("tdf", Subcommand::TestDefault),
            ("deny", Subcommand::Deny),
            ("d", Subcommand::Deny),
            ("machete", Subcommand::Machete),
            ("m", Subcommand::Machete),
            ("bench-compile", Subcommand::BenchCompile),
            ("bc", Subcommand::BenchCompile),
            ("pc", Subcommand::Pc),
            ("ci", Subcommand::Ci),
        ];
        for (token, expected) in expectations {
            assert_eq!(resolve(token), Some(*expected), "token: {token}");
        }
    }

    #[test]
    fn unknown_tokens_are_rejected() {
        assert_eq!(resolve("nope"), None);
        assert_eq!(resolve(""), None);
        assert_eq!(resolve("Build"), None);
        assert_eq!(resolve("--help"), None);
    }

    #[test]
    fn every_name_and_alias_is_unique() {
        let mut seen: Vec<&str> = Vec::new();
        for entry in TABLE {
            assert!(
                !seen.contains(&entry.name),
                "duplicate token: {}",
                entry.name
            );
            seen.push(entry.name);
            for alias in entry.aliases {
                assert!(!seen.contains(alias), "duplicate token: {alias}");
                seen.push(alias);
            }
        }
    }

    #[test]
    fn no_arguments_is_no_args_outcome() {
        assert_eq!(parse(&[]), ParseOutcome::NoArgs);
    }

    #[test]
    fn help_flags_are_recognised() {
        assert_eq!(parse(&["--help".to_owned()]), ParseOutcome::Help);
        assert_eq!(parse(&["-h".to_owned()]), ParseOutcome::Help);
        assert_eq!(parse(&["help".to_owned()]), ParseOutcome::Help);
    }

    #[test]
    fn unknown_subcommand_is_reported() {
        assert_eq!(
            parse(&["nope".to_owned()]),
            ParseOutcome::Unknown("nope".to_owned())
        );
    }

    #[test]
    fn extra_arguments_after_a_known_subcommand_are_rejected() {
        assert_eq!(
            parse(&["build".to_owned(), "extra".to_owned()]),
            ParseOutcome::ExtraArgs("build".to_owned())
        );
    }

    #[test]
    fn a_single_known_subcommand_runs() {
        assert_eq!(
            parse(&["build".to_owned()]),
            ParseOutcome::Run(Subcommand::Build)
        );
        assert_eq!(
            parse(&["b".to_owned()]),
            ParseOutcome::Run(Subcommand::Build)
        );
    }

    #[test]
    fn usage_error_messages_are_single_lines_naming_the_problem() {
        use super::{extra_args_message, no_args_message, unknown_subcommand_message};

        assert_eq!(no_args_message(), "no subcommand given");
        assert!(!no_args_message().contains('\n'));

        let unknown = unknown_subcommand_message("bogus");
        assert_eq!(unknown, "unknown subcommand `bogus`");
        assert!(!unknown.contains('\n'));

        let extra = extra_args_message("build");
        assert_eq!(extra, "unexpected argument(s) after `build`");
        assert!(!extra.contains('\n'));
    }
}
