//! Shorter command output for agents. Pure text in, text out.
//!
//! `compress(command, output, exit_code)` returns the output unchanged when it is small, when no
//! filter helps, when a filter panics, or when the result would hide an error or a warning.

pub mod cli;
mod detect;
mod filters;
mod generic;
mod guard;
mod pipeline;
mod rules;
pub mod stats;
mod text;

use std::panic::{AssertUnwindSafe, catch_unwind};

/// Output shorter than this is returned as it is.
pub const MIN_COMPRESS_BYTES: usize = 2048;

const NO_FILTER: &str = "none";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Compressed {
    pub text: String,
    pub saved_bytes: usize,
    pub filter: &'static str,
}

pub fn compress(command: &str, output: &str, exit_code: Option<i32>) -> Compressed {
    let result = if output.len() < MIN_COMPRESS_BYTES {
        unchanged(output)
    } else {
        compress_large(command, output, exit_code)
    };
    stats::record(output.len(), result.text.len());
    result
}

fn compress_large(command: &str, output: &str, exit_code: Option<i32>) -> Compressed {
    let attempt = catch_unwind(AssertUnwindSafe(|| pipeline::run(command, output, exit_code)));
    match attempt {
        Ok(Some(outcome)) => Compressed {
            saved_bytes: output.len() - outcome.text.len(),
            text: outcome.text,
            filter: outcome.filter,
        },
        _ => unchanged(output),
    }
}

fn unchanged(output: &str) -> Compressed {
    Compressed { text: output.to_string(), saved_bytes: 0, filter: NO_FILTER }
}

/// Number of built-in TOML rules that loaded.
pub fn builtin_rule_count() -> usize {
    rules::builtin_rule_count()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn small_output_is_returned_as_it_is() {
        let result = compress("cargo test", "ok\n", Some(0));
        assert_eq!(result, Compressed { text: "ok\n".into(), saved_bytes: 0, filter: "none" });
    }

    #[::core::prelude::v1::test]
    fn large_cargo_output_is_shortened() {
        let mut output = String::new();
        for number in 0..200 {
            output.push_str(&format!("   Compiling crate{number} v0.1.0\n"));
        }
        output.push_str("    Finished `dev` profile in 9s\n");
        let result = compress("cargo build 2>&1", &output, Some(0));
        assert_eq!(result.filter, "cargo-build");
        assert!(result.text.starts_with("cargo build ok (200 crates compiled)"));
        assert_eq!(result.saved_bytes, output.len() - result.text.len());
    }

    #[::core::prelude::v1::test]
    fn unknown_command_uses_rules_or_generic() {
        let output = "make[1]: Entering directory '/x'\n".repeat(100) + "gcc -O2 foo.c\n";
        let result = compress("make all", &output, Some(0));
        assert_eq!(result.filter, "make");
        assert!(result.text.contains("gcc -O2 foo.c"));
        assert!(result.text.len() < output.len());
    }

    #[::core::prelude::v1::test]
    fn repeated_lines_fall_back_to_generic() {
        let output = "polling server...\n".repeat(300);
        let result = compress("./custom-script.sh", &output, Some(0));
        assert_eq!(result.filter, "generic");
        assert_eq!(result.text, "polling server...  (x300)");
    }

    #[::core::prelude::v1::test]
    fn failed_run_never_loses_the_error() {
        let mut output = "noise line\n".repeat(300);
        output.push_str("error: the real problem\n");
        let result = compress("./build.sh", &output, Some(1));
        assert!(result.text.contains("error: the real problem"));
    }

    #[::core::prelude::v1::test]
    fn never_longer_than_input() {
        let output = (0..400).map(|number| format!("unique line {number}\n")).collect::<String>();
        let result = compress("./tool", &output, Some(0));
        assert!(result.text.len() <= output.len());
    }

    #[::core::prelude::v1::test]
    fn rules_load() {
        assert!(builtin_rule_count() >= 60);
    }
}
