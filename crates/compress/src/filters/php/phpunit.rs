//! PHPUnit: the totals plus each failure with its first detail lines. Dot progress is dropped.
//! Ported from RTK `php/phpunit_cmd.rs`.

use crate::detect::CommandInfo;
use regex::Regex;
use std::sync::LazyLock;

const MAX_FAILURES_SHOWN: usize = 15;
const MAX_DETAIL_LINES: usize = 4;

static FAILURE_HEADING: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\d+\) \S").expect("valid heading regex"));

#[derive(Default)]
struct Counts {
    tests: usize,
    assertions: usize,
    failures: usize,
    errors: usize,
    skipped: usize,
}

pub fn filter(output: &str, _command: &CommandInfo) -> Option<String> {
    let mut failures: Vec<Vec<String>> = Vec::new();
    let mut current: Vec<String> = Vec::new();
    let mut in_failures = false;
    let counts = parse_counts(output);

    for line in output.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with("OK (") {
            return Some(format!("PHPUnit: {trimmed}"));
        }
        if trimmed.starts_with("OK, but") {
            return Some(ok_with_skipped(&counts));
        }
        if is_failure_intro(trimmed) {
            in_failures = true;
        } else if trimmed == "FAILURES!" || trimmed == "ERRORS!" {
            close_failure(&mut failures, &mut current);
            in_failures = false;
        } else if in_failures {
            collect_line(&mut failures, &mut current, trimmed);
        }
    }
    close_failure(&mut failures, &mut current);

    if failures.is_empty() {
        return (counts.tests > 0).then(|| format!("PHPUnit: {} tests, {} assertions", counts.tests, counts.assertions));
    }
    Some(render_failures(&counts, &failures))
}

fn is_failure_intro(trimmed: &str) -> bool {
    let intro = trimmed.starts_with("There was") || trimmed.starts_with("There were");
    intro && (trimmed.contains("failure") || trimmed.contains("error"))
}

fn collect_line(failures: &mut Vec<Vec<String>>, current: &mut Vec<String>, trimmed: &str) {
    if FAILURE_HEADING.is_match(trimmed) {
        close_failure(failures, current);
    }
    if !trimmed.is_empty() {
        current.push(trimmed.to_string());
    }
}

fn close_failure(failures: &mut Vec<Vec<String>>, current: &mut Vec<String>) {
    if !current.is_empty() {
        failures.push(std::mem::take(current));
    }
}

fn ok_with_skipped(counts: &Counts) -> String {
    let mut text = format!("PHPUnit: {} tests, {} assertions", counts.tests, counts.assertions);
    if counts.skipped > 0 {
        text.push_str(&format!(", {} skipped", counts.skipped));
    }
    text
}

fn render_failures(counts: &Counts, failures: &[Vec<String>]) -> String {
    let mut text = format!("PHPUnit: {} tests, {} assertions, {} failures", counts.tests, counts.assertions, counts.failures);
    if counts.errors > 0 {
        text.push_str(&format!(", {} errors", counts.errors));
    }
    for failure in failures.iter().take(MAX_FAILURES_SHOWN) {
        text.push_str(&format!("\n\n{}", failure[0]));
        for detail in failure.iter().skip(1).take(MAX_DETAIL_LINES) {
            text.push_str(&format!("\n  {detail}"));
        }
    }
    if failures.len() > MAX_FAILURES_SHOWN {
        text.push_str(&format!("\n\n... +{} more failures", failures.len() - MAX_FAILURES_SHOWN));
    }
    text
}

fn parse_counts(output: &str) -> Counts {
    let mut counts = Counts::default();
    for line in output.lines().map(str::trim).filter(|line| line.starts_with("Tests:")) {
        for part in line.split(',') {
            let mut words = part.split_whitespace();
            let key = words.next().unwrap_or("");
            let value: usize = words.next().unwrap_or("").trim_end_matches('.').parse().unwrap_or(0);
            match key {
                "Tests:" => counts.tests = value,
                "Assertions:" => counts.assertions = value,
                key if key.starts_with("Failures") => counts.failures += value,
                key if key.starts_with("Errors") => counts.errors += value,
                key if key.starts_with("Skipped") => counts.skipped = value,
                _ => {}
            }
        }
    }
    counts
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn passing_run() {
        let output = "PHPUnit 10.5.0 by Sebastian Bergmann.\n\n.....                                                               5 / 5 (100%)\n\nTime: 00:00.012, Memory: 8.00 MB\n\nOK (5 tests, 9 assertions)\n";
        assert_eq!(filter(output, &CommandInfo::default()).unwrap(), "PHPUnit: OK (5 tests, 9 assertions)");
    }

    #[::core::prelude::v1::test]
    fn failing_run_lists_failures() {
        let output = "..F\n\nTime: 00:00.010, Memory: 8.00 MB\n\nThere was 1 failure:\n\n1) App\\MathTest::testAdd\nFailed asserting that 3 matches expected 4.\n\n/app/tests/MathTest.php:12\n\nFAILURES!\nTests: 3, Assertions: 3, Failures: 1.\n";
        let text = filter(output, &CommandInfo::default()).unwrap();
        assert_eq!(
            text,
            "PHPUnit: 3 tests, 3 assertions, 1 failures\n\n1) App\\MathTest::testAdd\n  Failed asserting that 3 matches expected 4.\n  /app/tests/MathTest.php:12"
        );
    }

    #[::core::prelude::v1::test]
    fn unknown_output() {
        assert!(filter("PHP Fatal error: nope", &CommandInfo::default()).is_none());
    }
}
