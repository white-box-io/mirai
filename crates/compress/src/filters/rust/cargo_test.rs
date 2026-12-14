//! `cargo test`: one line when everything passed, the failure blocks and warnings when not.
//! Ported from RTK `cargo_cmd.rs::filter_cargo_test`.

use super::cargo_build;
use crate::detect::CommandInfo;
use regex::Regex;
use std::sync::LazyLock;

const MAX_FAILURE_LINES: usize = 25;

static RESULT_LINE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"test result: (\w+)\.\s+(\d+) passed;\s+(\d+) failed;\s+(\d+) ignored;\s+(\d+) measured;\s+(\d+) filtered out(?:;\s+finished in ([\d.]+)s)?")
        .expect("valid cargo test result regex")
});

pub fn filter(output: &str, _command: &CommandInfo) -> Option<String> {
    let parsed = parse(output);
    if parsed.result_lines.is_empty() && parsed.failures.is_empty() {
        return compile_failure_text(output);
    }
    let mut lines = Vec::new();
    match parsed.totals_if_all_ok() {
        Some(totals) => lines.push(totals.summary()),
        None => lines.extend(failure_report(&parsed)),
    }
    lines.extend(cargo_build::warning_lines(output));
    Some(lines.join("\n"))
}

fn compile_failure_text(output: &str) -> Option<String> {
    let blocks = cargo_build::error_blocks(output);
    if blocks.is_empty() {
        return None;
    }
    Some(format!("cargo test: build failed ({} errors)\n{}", blocks.len(), blocks.join("\n\n")))
}

#[derive(Default)]
struct Parsed {
    result_lines: Vec<String>,
    failures: Vec<Vec<String>>,
    other_errors: Vec<String>,
}

fn parse(output: &str) -> Parsed {
    let mut parsed = Parsed::default();
    let mut in_failures = false;
    let mut in_name_list = false;
    let mut current: Vec<String> = Vec::new();

    for line in output.lines() {
        if is_noise(line) {
            continue;
        }
        if line.starts_with("test result:") {
            close_failure(&mut parsed, &mut current);
            in_failures = false;
            in_name_list = false;
            parsed.result_lines.push(line.to_string());
        } else if in_name_list {
            continue;
        } else if line == "failures:" {
            in_name_list = in_failures;
            in_failures = true;
            if in_name_list {
                close_failure(&mut parsed, &mut current);
            }
        } else if in_failures {
            collect_failure_line(&mut parsed, &mut current, line);
        } else if line.starts_with("error:") {
            parsed.other_errors.push(line.to_string());
        }
    }
    close_failure(&mut parsed, &mut current);
    parsed
}

fn is_noise(line: &str) -> bool {
    let trimmed = line.trim_start();
    let progress = ["Compiling", "Downloading", "Downloaded", "Finished", "Running", "Doc-tests"]
        .iter()
        .any(|word| trimmed.starts_with(word));
    let passing_test = line.starts_with("test ") && (line.ends_with("... ok") || line.ends_with("... ignored"));
    progress || passing_test || line.starts_with("running ")
}

fn collect_failure_line(parsed: &mut Parsed, current: &mut Vec<String>, line: &str) {
    if line.starts_with("---- ") {
        close_failure(parsed, current);
    }
    if line.trim().is_empty() {
        return;
    }
    current.push(line.to_string());
}

fn close_failure(parsed: &mut Parsed, current: &mut Vec<String>) {
    if !current.is_empty() {
        parsed.failures.push(std::mem::take(current));
    }
}

#[derive(Default)]
struct Totals {
    passed: usize,
    ignored: usize,
    filtered_out: usize,
    suites: usize,
    seconds: f64,
}

impl Parsed {
    fn totals_if_all_ok(&self) -> Option<Totals> {
        if !self.failures.is_empty() || !self.other_errors.is_empty() {
            return None;
        }
        let mut totals = Totals::default();
        for line in &self.result_lines {
            let captures = RESULT_LINE.captures(line)?;
            if &captures[1] != "ok" {
                return None;
            }
            totals.passed += captures[2].parse::<usize>().ok()?;
            totals.ignored += captures[4].parse::<usize>().ok()?;
            totals.filtered_out += captures[6].parse::<usize>().ok()?;
            totals.seconds += captures.get(7).and_then(|time| time.as_str().parse::<f64>().ok()).unwrap_or(0.0);
            totals.suites += 1;
        }
        (totals.suites > 0).then_some(totals)
    }
}

impl Totals {
    fn summary(&self) -> String {
        let mut parts = vec![format!("{} passed", self.passed)];
        if self.ignored > 0 {
            parts.push(format!("{} ignored", self.ignored));
        }
        if self.filtered_out > 0 {
            parts.push(format!("{} filtered out", self.filtered_out));
        }
        let suites = if self.suites == 1 { "1 suite".to_string() } else { format!("{} suites", self.suites) };
        format!("cargo test: {} ({suites}, {:.2}s)", parts.join(", "), self.seconds)
    }
}

fn failure_report(parsed: &Parsed) -> Vec<String> {
    let mut lines = Vec::new();
    if !parsed.failures.is_empty() {
        lines.push(format!("FAILURES ({}):", parsed.failures.len()));
    }
    for (index, failure) in parsed.failures.iter().enumerate() {
        lines.push(format!("{}. {}", index + 1, failure[0]));
        lines.extend(failure.iter().skip(1).take(MAX_FAILURE_LINES - 1).map(|line| format!("   {}", line.trim())));
        if failure.len() > MAX_FAILURE_LINES {
            lines.push(format!("   ... ({} more lines)", failure.len() - MAX_FAILURE_LINES));
        }
    }
    lines.extend(parsed.other_errors.iter().cloned());
    lines.extend(parsed.result_lines.iter().cloned());
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    const PASSING: &str = "   Compiling app v0.1.0\n    Finished `test` profile in 2s\n     Running unittests src/lib.rs (target/debug/deps/app-1)\n\nrunning 2 tests\ntest tests::a ... ok\ntest tests::b ... ok\n\ntest result: ok. 2 passed; 0 failed; 1 ignored; 0 measured; 3 filtered out; finished in 0.01s\n\n   Doc-tests app\n\nrunning 1 test\ntest src/lib.rs - f (line 1) ... ok\n\ntest result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.20s\n";

    const FAILING: &str = "running 2 tests\ntest tests::a ... ok\ntest tests::b ... FAILED\n\nfailures:\n\n---- tests::b stdout ----\nthread 'tests::b' panicked at src/lib.rs:9:9:\nassertion `left == right` failed\n  left: 1\n right: 2\n\nfailures:\n    tests::b\n\ntest result: FAILED. 1 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s\n\nerror: test failed, to rerun pass `--lib`\n";

    #[::core::prelude::v1::test]
    fn all_passing_is_one_line() {
        let text = filter(PASSING, &CommandInfo::default()).unwrap();
        assert_eq!(text, "cargo test: 3 passed, 1 ignored, 3 filtered out (2 suites, 0.21s)");
    }

    #[::core::prelude::v1::test]
    fn failures_keep_panic_message() {
        let text = filter(FAILING, &CommandInfo::default()).unwrap();
        assert!(text.starts_with("FAILURES (1):\n1. ---- tests::b stdout ----"));
        assert!(text.contains("panicked at src/lib.rs:9:9"));
        assert!(text.contains("left: 1"));
        assert!(text.contains("test result: FAILED. 1 passed; 1 failed"));
        assert!(text.contains("error: test failed, to rerun pass `--lib`"));
    }

    #[::core::prelude::v1::test]
    fn compile_errors_are_reported() {
        let output = "   Compiling app v0.1.0\nerror[E0432]: unresolved import `x`\n --> src/lib.rs:1:5\n\nerror: could not compile `app`\n";
        let text = filter(output, &CommandInfo::default()).unwrap();
        assert!(text.starts_with("cargo test: build failed (1 errors)\nerror[E0432]"));
    }

    #[::core::prelude::v1::test]
    fn warnings_stay_visible() {
        let output = format!("warning: unused import: `x`\n --> src/lib.rs:1:5\n\n{PASSING}");
        let text = filter(&output, &CommandInfo::default()).unwrap();
        assert!(text.ends_with("warning: unused import: `x` (src/lib.rs:1:5)"));
    }
}
