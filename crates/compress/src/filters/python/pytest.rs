//! pytest: totals line plus, for each failure, the test name and the lines that explain it.
//! Ported from RTK `pytest_cmd.rs::filter_pytest_output`.

use crate::detect::CommandInfo;
use crate::text::truncate_chars;
use regex::Regex;
use std::sync::LazyLock;

const MAX_FAILURE_DETAILS: usize = 20;
const MAX_TRACEBACK_LINES: usize = 3;
const MAX_ERROR_LINES: usize = 4;
const MAX_LINE_CHARS: usize = 100;

static SUMMARY_LINE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"^(?:=+\s*)?\d+ [^,\r\n=]+?(?:, \d+ [^,\r\n=]+?)* in \d+(?:\.\d+)?(?:s| seconds)(?: \((?:\d+ days?, )?\d+:\d{2}:\d{2}\))?(?:\s*=+)?$",
    )
    .expect("valid pytest summary regex")
});

#[derive(PartialEq)]
enum Section {
    Header,
    Failures,
    ShortSummary,
}

pub fn filter(output: &str, _command: &CommandInfo) -> Option<String> {
    let parsed = parse(output);
    let counts = parse_counts(&parsed.summary_line);
    if counts.is_empty() {
        let none_collected = output.contains("no tests ran") || output.contains("collected 0 items");
        return none_collected.then(|| "Pytest: No tests collected".to_string());
    }
    Some(render(&counts, &parsed))
}

#[derive(Default)]
struct Parsed {
    summary_line: String,
    blocks: Vec<String>,
    short_failures: Vec<String>,
    expected_failures: Vec<String>,
}

fn parse(output: &str) -> Parsed {
    let mut parsed = Parsed::default();
    let mut section = Section::Header;
    let mut current: Vec<String> = Vec::new();

    for line in output.lines() {
        let trimmed = line.trim();
        if SUMMARY_LINE.is_match(trimmed) {
            parsed.summary_line = trimmed.to_string();
        } else if is_section_banner(trimmed, "FAILURES") || is_section_banner(trimmed, "ERRORS") {
            close_block(&mut parsed, &mut current);
            section = Section::Failures;
        } else if is_section_banner(trimmed, "short test summary") {
            close_block(&mut parsed, &mut current);
            section = Section::ShortSummary;
        } else if is_section_banner(trimmed, "warnings summary") || is_section_banner(trimmed, "test session starts") {
            close_block(&mut parsed, &mut current);
            section = Section::Header;
        } else {
            match section {
                Section::Failures => collect_failure_line(&mut parsed, &mut current, line, trimmed),
                Section::ShortSummary => collect_short_summary_line(&mut parsed, trimmed),
                Section::Header => {}
            }
        }
    }
    close_block(&mut parsed, &mut current);
    parsed
}

fn is_section_banner(trimmed: &str, title: &str) -> bool {
    trimmed.starts_with("===") && trimmed.contains(title)
}

fn collect_failure_line(parsed: &mut Parsed, current: &mut Vec<String>, line: &str, trimmed: &str) {
    if trimmed.starts_with("===") {
        return;
    }
    if is_block_header(trimmed) {
        close_block(parsed, current);
        current.push(trimmed.to_string());
    } else if !trimmed.is_empty() {
        current.push(line.trim_end().to_string());
    }
}

fn collect_short_summary_line(parsed: &mut Parsed, trimmed: &str) {
    if trimmed.starts_with("FAILED") || trimmed.starts_with("ERROR") {
        parsed.short_failures.push(trimmed.to_string());
    } else if trimmed.starts_with("XFAIL") || trimmed.starts_with("XPASS") {
        parsed.expected_failures.push(trimmed.to_string());
    }
}

fn close_block(parsed: &mut Parsed, current: &mut Vec<String>) {
    if !current.is_empty() {
        parsed.blocks.push(current.join("\n"));
        current.clear();
    }
}

#[derive(Default)]
struct Counts {
    passed: usize,
    failed: usize,
    skipped: usize,
    xfailed: usize,
    xpassed: usize,
    errors: usize,
    duration: Option<String>,
}

impl Counts {
    fn is_empty(&self) -> bool {
        self.passed + self.failed + self.skipped + self.xfailed + self.xpassed + self.errors == 0
    }
}

fn parse_counts(summary: &str) -> Counts {
    let mut counts = Counts { duration: parse_duration(summary), ..Counts::default() };
    for part in summary.split(',') {
        let words: Vec<&str> = part.split_whitespace().collect();
        for (index, word) in words.iter().enumerate().skip(1) {
            let Ok(number) = words[index - 1].parse::<usize>() else {
                continue;
            };
            if word.contains("xpassed") {
                counts.xpassed = number;
            } else if word.contains("xfailed") {
                counts.xfailed = number;
            } else if word.contains("passed") {
                counts.passed = number;
            } else if word.contains("failed") {
                counts.failed = number;
            } else if word.contains("skipped") {
                counts.skipped = number;
            } else if word.starts_with("error") {
                counts.errors = number;
            }
        }
    }
    counts
}

fn parse_duration(summary: &str) -> Option<String> {
    let unwrapped = summary.trim().trim_matches('=').trim();
    let (_, tail) = unwrapped.rsplit_once(" in ")?;
    let mut words = tail.split_whitespace();
    let first = words.next()?;
    let seconds = match first.strip_suffix('s') {
        Some(seconds) => seconds,
        None if words.next() == Some("seconds") => first,
        None => return None,
    };
    seconds.parse::<f64>().ok()?;
    Some(format!("{seconds}s"))
}

fn render(counts: &Counts, parsed: &Parsed) -> String {
    let duration = counts.duration.as_deref().map(|value| format!(" in {value}")).unwrap_or_default();
    let has_extras = counts.skipped + counts.xfailed + counts.xpassed > 0 || !parsed.expected_failures.is_empty();
    if counts.failed == 0 && counts.errors == 0 && counts.passed > 0 && !has_extras {
        return format!("Pytest: {} passed{duration}", counts.passed);
    }

    let mut lines = vec![totals_line(counts, &duration)];
    if !parsed.expected_failures.is_empty() {
        lines.push("Expected-failure outcomes:".to_string());
        lines.extend(parsed.expected_failures.iter().map(|line| format!("  {}", truncate_chars(line, 120))));
    }
    lines.extend(failure_lines(parsed));
    lines.join("\n")
}

fn totals_line(counts: &Counts, duration: &str) -> String {
    let mut text = format!("Pytest: {} passed, {} failed", counts.passed, counts.failed);
    for (amount, label) in [(counts.skipped, "skipped"), (counts.xfailed, "xfailed"), (counts.xpassed, "xpassed")] {
        if amount > 0 {
            text.push_str(&format!(", {amount} {label}"));
        }
    }
    if counts.errors > 0 {
        let noun = if counts.errors == 1 { "error" } else { "errors" };
        text.push_str(&format!(", {} {noun}", counts.errors));
    }
    text.push_str(duration);
    text
}

fn failure_lines(parsed: &Parsed) -> Vec<String> {
    let mut lines = Vec::new();
    if parsed.blocks.is_empty() {
        lines.extend(parsed.short_failures.iter().map(|line| truncate_chars(line, 160)));
        return lines;
    }
    lines.push(String::new());
    lines.push("Failures:".to_string());
    for (index, block) in parsed.blocks.iter().enumerate() {
        if index < MAX_FAILURE_DETAILS {
            lines.extend(describe_block(index + 1, block));
        } else {
            lines.push(format!("{}. {}", index + 1, block.lines().next().unwrap_or("").trim_matches('_').trim()));
        }
    }
    lines
}

fn describe_block(number: usize, block: &str) -> Vec<String> {
    let all: Vec<&str> = block.lines().collect();
    let Some(first) = all.first() else {
        return Vec::new();
    };
    let title = first.trim_matches('_').trim();
    let label = match title.strip_prefix("ERROR ") {
        Some(what) => format!("{number}. [ERROR] {what}"),
        None => format!("{number}. [FAIL] {title}"),
    };
    let mut lines = vec![label];
    lines.extend(relevant_lines(&all[1..]).into_iter().map(|line| format!("     {}", truncate_chars(line.trim(), MAX_LINE_CHARS))));
    lines
}

/// Keeps the `E` lines (first and last few), the failing file location and a few assert/error lines.
fn relevant_lines<'a>(body: &[&'a str]) -> Vec<&'a str> {
    let traceback_end = body.iter().position(|line| is_captured_section(line)).unwrap_or(body.len());
    let traceback = &body[..traceback_end];
    let error_total = traceback.iter().filter(|line| is_error_line(line)).count();
    let error_shown = error_total.min(MAX_ERROR_LINES);
    let error_head = error_shown / 2;
    let error_tail_start = error_total - (error_shown - error_head);
    let location = traceback.iter().rposition(|line| !is_error_line(line) && frame_file(line).is_some());
    let mut context_left = MAX_TRACEBACK_LINES.saturating_sub(error_shown + usize::from(location.is_some()));

    let mut kept = Vec::new();
    let mut error_index = 0;
    for (index, line) in traceback.iter().enumerate() {
        if is_error_line(line) {
            error_index += 1;
            if error_index == error_head + 1 && error_tail_start > error_head {
                kept.push("… more E lines");
            }
            if error_index <= error_head || error_index > error_tail_start {
                kept.push(*line);
            }
        } else if Some(index) == location {
            kept.push(*line);
        } else if is_relevant(line) && context_left > 0 {
            context_left -= 1;
            kept.push(*line);
        }
    }
    kept
}

fn is_relevant(line: &str) -> bool {
    let trimmed = line.trim();
    let lowered = line.to_lowercase();
    trimmed.starts_with('>') || lowered.contains("assert") || lowered.contains("error") || line.contains(".py:")
}

fn is_error_line(line: &str) -> bool {
    line.strip_prefix("E ").is_some_and(|rest| !rest.trim_start().starts_with("= "))
}

fn is_block_header(line: &str) -> bool {
    line.trim_start_matches('_')
        .strip_prefix(' ')
        .and_then(|rest| rest.trim_end_matches('_').strip_suffix(' '))
        .is_some_and(|title| title.chars().any(|c| c != '_' && !c.is_whitespace()))
}

fn frame_file(line: &str) -> Option<&str> {
    if line.starts_with(|c: char| c.is_whitespace() || c == '>') {
        return None;
    }
    line.match_indices(".py:")
        .find(|(at, _)| line[at + 4..].starts_with(|c: char| c.is_ascii_digit()))
        .map(|(at, _)| &line[..at + 3])
        .filter(|file| !file.contains(" = "))
}

fn is_captured_section(line: &str) -> bool {
    line.starts_with("---") && line.contains(" Captured ")
}

#[cfg(test)]
mod tests {
    use super::*;

    const PASSING: &str = "============================= test session starts =============================\ncollected 3 items\n\ntests/test_a.py ...                                                      [100%]\n\n============================== 3 passed in 0.12s ==============================\n";

    const FAILING: &str = "============================= test session starts =============================\ncollected 2 items\n\ntests/test_a.py .F                                                       [100%]\n\n=================================== FAILURES ===================================\n__________________________________ test_sum ____________________________________\n\n    def test_sum():\n>       assert add(1, 2) == 4\nE       assert 3 == 4\nE        +  where 3 = add(1, 2)\n\ntests/test_a.py:5: AssertionError\n=========================== short test summary info ============================\nFAILED tests/test_a.py::test_sum - assert 3 == 4\n========================= 1 failed, 1 passed in 0.05s ==========================\n";

    #[::core::prelude::v1::test]
    fn all_passed_is_one_line() {
        assert_eq!(filter(PASSING, &CommandInfo::default()).unwrap(), "Pytest: 3 passed in 0.12s");
    }

    #[::core::prelude::v1::test]
    fn failure_shows_name_error_and_location() {
        let text = filter(FAILING, &CommandInfo::default()).unwrap();
        assert!(text.starts_with("Pytest: 1 passed, 1 failed in 0.05s"));
        assert!(text.contains("1. [FAIL] test_sum"));
        assert!(text.contains("E       assert 3 == 4"));
        assert!(text.contains("tests/test_a.py:5: AssertionError"));
        assert!(!text.contains("short test summary"));
    }

    #[::core::prelude::v1::test]
    fn failed_lines_are_used_when_there_are_no_blocks() {
        let output = "=========================== short test summary info ============================\nFAILED tests/test_a.py::test_x - boom\n========================= 1 failed, 4 passed in 1.00s ==========================\n";
        let text = filter(output, &CommandInfo::default()).unwrap();
        assert_eq!(text, "Pytest: 4 passed, 1 failed in 1.00s\nFAILED tests/test_a.py::test_x - boom");
    }

    #[::core::prelude::v1::test]
    fn no_summary_means_no_filter() {
        assert!(filter("Traceback (most recent call last):\n  boom", &CommandInfo::default()).is_none());
    }
}
