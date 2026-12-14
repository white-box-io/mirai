use crate::text::{contains_ignore_case, has_line_starting_with};

const FAILURE_WORDS: [&str; 3] = ["error", "fail", "panic"];

/// A compressed text is used only if it is shorter and keeps the error signal of the raw output.
pub fn is_acceptable(raw: &str, compressed: &str, exit_code: Option<i32>) -> bool {
    if compressed.len() >= raw.len() {
        return false;
    }
    if loses_failure_signal(raw, compressed, exit_code) {
        return false;
    }
    !loses_warnings(raw, compressed)
}

fn loses_failure_signal(raw: &str, compressed: &str, exit_code: Option<i32>) -> bool {
    let command_failed = exit_code.is_some_and(|code| code != 0);
    if !command_failed {
        return false;
    }
    mentions_any(raw, &FAILURE_WORDS) && !mentions_any(compressed, &FAILURE_WORDS)
}

fn loses_warnings(raw: &str, compressed: &str) -> bool {
    has_line_starting_with(raw, "warning") && !contains_ignore_case(compressed, "warn")
}

fn mentions_any(text: &str, words: &[&str]) -> bool {
    words.iter().any(|word| contains_ignore_case(text, word))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn rejects_longer_text() {
        assert!(!is_acceptable("abc", "abcd", Some(0)));
    }

    #[::core::prelude::v1::test]
    fn rejects_failed_run_without_error_words() {
        let raw = "line\nerror[E0425]: cannot find value\nmore lines here";
        assert!(!is_acceptable(raw, "build done", Some(101)));
        assert!(is_acceptable(raw, "1 error", Some(101)));
    }

    #[::core::prelude::v1::test]
    fn rejects_dropped_warnings() {
        let raw = "warning: unused variable `x`\n --> src/lib.rs:1:1\nand some padding";
        assert!(!is_acceptable(raw, "ok", Some(0)));
        assert!(is_acceptable(raw, "1 warning", Some(0)));
    }

    #[::core::prelude::v1::test]
    fn accepts_clean_success() {
        let raw = "test a ... ok\ntest b ... ok\ntest result: ok. 2 passed; 0 failed";
        assert!(is_acceptable(raw, "cargo test: 2 passed", Some(0)));
    }
}
