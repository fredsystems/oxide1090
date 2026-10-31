// Copyright (C) 2026 Fred Clausen
// SPDX-License-Identifier: GPL-3.0-or-later

//! Builds the ordered list of commands ("steps") each subcommand runs.
//!
//! Plans are plain data rather than imperative function calls, so they can
//! be unit-tested without spawning any process (see the `tests` module
//! below).

use crate::cli::Subcommand;

/// One command to run: a program and its arguments, in the order
/// `std::process::Command` should see them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Step {
    /// The program to run (resolved against `PATH`).
    pub(crate) program: &'static str,
    /// The program's arguments, in order.
    pub(crate) args: Vec<&'static str>,
}

impl Step {
    /// Build a [`Step`] from a program name and its arguments.
    fn new(program: &'static str, args: &[&'static str]) -> Self {
        Self {
            program,
            args: args.to_vec(),
        }
    }
}

/// `build` (`b`): `cargo build --workspace --all-targets --all-features`.
fn build_steps() -> Vec<Step> {
    vec![Step::new(
        "cargo",
        &["build", "--workspace", "--all-targets", "--all-features"],
    )]
}

/// `check` (`c`): `cargo clippy --workspace --all-targets --all-features --
/// -D warnings`.
fn check_steps() -> Vec<Step> {
    vec![Step::new(
        "cargo",
        &[
            "clippy",
            "--workspace",
            "--all-targets",
            "--all-features",
            "--",
            "-D",
            "warnings",
        ],
    )]
}

/// `check-default` (`cdf`): `cargo clippy --workspace --all-targets -- -D
/// warnings`.
fn check_default_steps() -> Vec<Step> {
    vec![Step::new(
        "cargo",
        &[
            "clippy",
            "--workspace",
            "--all-targets",
            "--",
            "-D",
            "warnings",
        ],
    )]
}

/// `fmt-check` (`fc`): `cargo fmt --all --check`.
fn fmt_check_steps() -> Vec<Step> {
    vec![Step::new("cargo", &["fmt", "--all", "--check"])]
}

/// `fmt` (`f`): `cargo fmt --all`.
fn fmt_steps() -> Vec<Step> {
    vec![Step::new("cargo", &["fmt", "--all"])]
}

/// `typos` (`ty`): `typos`.
fn typos_steps() -> Vec<Step> {
    vec![Step::new("typos", &[])]
}

/// `markdown` (`md`): `markdownlint-cli2 "**/*.md" "!target"`.
fn markdown_steps() -> Vec<Step> {
    vec![Step::new("markdownlint-cli2", &["**/*.md", "!target"])]
}

/// `lint` (`l`): `check`, `fmt-check`, `typos`, `markdown`, in order.
fn lint_steps() -> Vec<Step> {
    [
        check_steps(),
        fmt_check_steps(),
        typos_steps(),
        markdown_steps(),
    ]
    .concat()
}

/// `test` (`t`): `cargo nextest run --workspace --all-features
/// --no-tests=pass`, then `cargo test --workspace --doc --all-features`.
fn test_steps() -> Vec<Step> {
    vec![
        Step::new(
            "cargo",
            &[
                "nextest",
                "run",
                "--workspace",
                "--all-features",
                "--no-tests=pass",
            ],
        ),
        Step::new("cargo", &["test", "--workspace", "--doc", "--all-features"]),
    ]
}

/// `test-default` (`tdf`): the same two commands as [`test_steps`], without
/// `--all-features`.
fn test_default_steps() -> Vec<Step> {
    vec![
        Step::new(
            "cargo",
            &["nextest", "run", "--workspace", "--no-tests=pass"],
        ),
        Step::new("cargo", &["test", "--workspace", "--doc"]),
    ]
}

/// `deny` (`d`): `cargo deny --locked check`.
fn deny_steps() -> Vec<Step> {
    vec![Step::new("cargo", &["deny", "--locked", "check"])]
}

/// `machete` (`m`): `cargo-machete`.
fn machete_steps() -> Vec<Step> {
    vec![Step::new("cargo-machete", &[])]
}

/// `bench-compile` (`bc`): `cargo bench --workspace --no-run`.
fn bench_compile_steps() -> Vec<Step> {
    vec![Step::new("cargo", &["bench", "--workspace", "--no-run"])]
}

/// `pc`: `test`, then `machete`.
fn pc_steps() -> Vec<Step> {
    [test_steps(), machete_steps()].concat()
}

/// `ci`: `lint`, `deny`, `machete`, `build`, `test`, `bench-compile`,
/// `check-default`, `test-default`, in order.
fn ci_steps() -> Vec<Step> {
    [
        lint_steps(),
        deny_steps(),
        machete_steps(),
        build_steps(),
        test_steps(),
        bench_compile_steps(),
        check_default_steps(),
        test_default_steps(),
    ]
    .concat()
}

/// The ordered list of commands `subcommand` runs.
#[must_use]
pub(crate) fn plan(subcommand: Subcommand) -> Vec<Step> {
    match subcommand {
        Subcommand::Build => build_steps(),
        Subcommand::Check => check_steps(),
        Subcommand::CheckDefault => check_default_steps(),
        Subcommand::FmtCheck => fmt_check_steps(),
        Subcommand::Fmt => fmt_steps(),
        Subcommand::Typos => typos_steps(),
        Subcommand::Markdown => markdown_steps(),
        Subcommand::Lint => lint_steps(),
        Subcommand::Test => test_steps(),
        Subcommand::TestDefault => test_default_steps(),
        Subcommand::Deny => deny_steps(),
        Subcommand::Machete => machete_steps(),
        Subcommand::BenchCompile => bench_compile_steps(),
        Subcommand::Pc => pc_steps(),
        Subcommand::Ci => ci_steps(),
    }
}

#[cfg(test)]
mod tests {
    use super::{Step, plan};
    use crate::cli::Subcommand;

    /// Test-local `Step` constructor, mirroring `Step::new` but independent
    /// of it, so these assertions do not just compare the production helper
    /// against itself.
    fn step(program: &'static str, args: &[&'static str]) -> Step {
        Step {
            program,
            args: args.to_vec(),
        }
    }

    #[test]
    fn build_runs_cargo_build() {
        assert_eq!(
            plan(Subcommand::Build),
            vec![step(
                "cargo",
                &["build", "--workspace", "--all-targets", "--all-features"]
            )]
        );
    }

    #[test]
    fn check_runs_clippy_all_features() {
        assert_eq!(
            plan(Subcommand::Check),
            vec![step(
                "cargo",
                &[
                    "clippy",
                    "--workspace",
                    "--all-targets",
                    "--all-features",
                    "--",
                    "-D",
                    "warnings"
                ]
            )]
        );
    }

    #[test]
    fn check_default_runs_clippy_without_all_features() {
        assert_eq!(
            plan(Subcommand::CheckDefault),
            vec![step(
                "cargo",
                &[
                    "clippy",
                    "--workspace",
                    "--all-targets",
                    "--",
                    "-D",
                    "warnings"
                ]
            )]
        );
    }

    #[test]
    fn fmt_check_runs_cargo_fmt_check() {
        assert_eq!(
            plan(Subcommand::FmtCheck),
            vec![step("cargo", &["fmt", "--all", "--check"])]
        );
    }

    #[test]
    fn fmt_runs_cargo_fmt() {
        assert_eq!(
            plan(Subcommand::Fmt),
            vec![step("cargo", &["fmt", "--all"])]
        );
    }

    #[test]
    fn typos_runs_typos() {
        assert_eq!(plan(Subcommand::Typos), vec![step("typos", &[])]);
    }

    #[test]
    fn markdown_runs_markdownlint_cli2() {
        assert_eq!(
            plan(Subcommand::Markdown),
            vec![step("markdownlint-cli2", &["**/*.md", "!target"])]
        );
    }

    #[test]
    fn deny_runs_cargo_deny_locked_check() {
        assert_eq!(
            plan(Subcommand::Deny),
            vec![step("cargo", &["deny", "--locked", "check"])]
        );
    }

    #[test]
    fn machete_runs_cargo_machete() {
        assert_eq!(plan(Subcommand::Machete), vec![step("cargo-machete", &[])]);
    }

    #[test]
    fn bench_compile_runs_cargo_bench_no_run() {
        assert_eq!(
            plan(Subcommand::BenchCompile),
            vec![step("cargo", &["bench", "--workspace", "--no-run"])]
        );
    }

    #[test]
    fn lint_expands_to_the_documented_sequence() {
        assert_eq!(
            plan(Subcommand::Lint),
            vec![
                step(
                    "cargo",
                    &[
                        "clippy",
                        "--workspace",
                        "--all-targets",
                        "--all-features",
                        "--",
                        "-D",
                        "warnings"
                    ]
                ),
                step("cargo", &["fmt", "--all", "--check"]),
                step("typos", &[]),
                step("markdownlint-cli2", &["**/*.md", "!target"]),
            ]
        );
    }

    #[test]
    fn test_expands_to_the_documented_sequence() {
        assert_eq!(
            plan(Subcommand::Test),
            vec![
                step(
                    "cargo",
                    &[
                        "nextest",
                        "run",
                        "--workspace",
                        "--all-features",
                        "--no-tests=pass"
                    ]
                ),
                step("cargo", &["test", "--workspace", "--doc", "--all-features"]),
            ]
        );
    }

    #[test]
    fn test_default_drops_all_features_from_both_commands() {
        assert_eq!(
            plan(Subcommand::TestDefault),
            vec![
                step(
                    "cargo",
                    &["nextest", "run", "--workspace", "--no-tests=pass"]
                ),
                step("cargo", &["test", "--workspace", "--doc"]),
            ]
        );
    }

    #[test]
    fn pc_expands_to_the_documented_sequence() {
        assert_eq!(
            plan(Subcommand::Pc),
            vec![
                step(
                    "cargo",
                    &[
                        "nextest",
                        "run",
                        "--workspace",
                        "--all-features",
                        "--no-tests=pass"
                    ]
                ),
                step("cargo", &["test", "--workspace", "--doc", "--all-features"]),
                step("cargo-machete", &[]),
            ]
        );
    }

    #[test]
    fn ci_expands_to_the_documented_sequence() {
        assert_eq!(
            plan(Subcommand::Ci),
            vec![
                // lint
                step(
                    "cargo",
                    &[
                        "clippy",
                        "--workspace",
                        "--all-targets",
                        "--all-features",
                        "--",
                        "-D",
                        "warnings"
                    ]
                ),
                step("cargo", &["fmt", "--all", "--check"]),
                step("typos", &[]),
                step("markdownlint-cli2", &["**/*.md", "!target"]),
                // deny
                step("cargo", &["deny", "--locked", "check"]),
                // machete
                step("cargo-machete", &[]),
                // build
                step(
                    "cargo",
                    &["build", "--workspace", "--all-targets", "--all-features"]
                ),
                // test
                step(
                    "cargo",
                    &[
                        "nextest",
                        "run",
                        "--workspace",
                        "--all-features",
                        "--no-tests=pass"
                    ]
                ),
                step("cargo", &["test", "--workspace", "--doc", "--all-features"]),
                // bench-compile
                step("cargo", &["bench", "--workspace", "--no-run"]),
                // check-default
                step(
                    "cargo",
                    &[
                        "clippy",
                        "--workspace",
                        "--all-targets",
                        "--",
                        "-D",
                        "warnings"
                    ]
                ),
                // test-default
                step(
                    "cargo",
                    &["nextest", "run", "--workspace", "--no-tests=pass"]
                ),
                step("cargo", &["test", "--workspace", "--doc"]),
            ]
        );
    }
}
