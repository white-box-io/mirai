//! jest, vitest and `npm test`: failure blocks plus the totals. Passing tests are dropped.
//! Reads the same totals RTK reads in `vitest_cmd.rs`, from the plain text reporters.

use crate::detect::CommandInfo;
use regex::Regex;
use std::sync::LazyLock;

const MAX_BLOCK_LINES: usize = 40;

static SUMMARY_LINE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^(Test Suites:|Tests:|Snapshots:|Time:|Test Files\s|Tests\s+\d|Duration\s)").expect("valid summary regex")
});

pub fn filter(output: &str, _command: &CommandInfo) -> Option<String> {
    let parsed = parse(output);
    if parsed.summary.is_empty() {
        return None;
    }
    let mut lines = Vec::new();
    for block in &parsed.blocks {
        lines.extend(render_block(block));
    }
    lines.extend(parsed.summary);
    Some(lines.join("\n"))
}

#[derive(Default)]
struct Parsed {
    blocks: Vec<Vec<String>>,
    summary: Vec<String>,
}

fn parse(output: &str) -> Parsed {
    let mut parsed = Parsed::default();
    let mut current: Option<Vec<String>> = None;

    for line in output.lines() {
        let trimmed = line.trim();
        if SUMMARY_LINE.is_match(trimmed) {
            close_block(&mut parsed, &mut current);
            parsed.summary.push(trimmed.split_whitespace().collect::<Vec<_>>().join(" "));
        } else if ends_block(trimmed) {
            close_block(&mut parsed, &mut current);
        } else if starts_failure(trimmed) {
            close_block(&mut parsed, &mut current);
            current = Some(vec![trimmed.to_string()]);
        } else if let Some(block) = current.as_mut()
            && !trimmed.is_empty()
            && !is_stack_noise(trimmed)
        {
            block.push(line.trim_end().to_string());
        }
    }
    close_block(&mut parsed, &mut current);
    parsed
}

fn close_block(parsed: &mut Parsed, current: &mut Option<Vec<String>>) {
    if let Some(block) = current.take() {
        parsed.blocks.push(block);
    }
}

fn starts_failure(trimmed: &str) -> bool {
    let is_bullet_failure = trimmed.starts_with('●') && !trimmed.contains("Console");
    is_bullet_failure
        || trimmed.starts_with("FAIL ")
        || trimmed.starts_with('×')
        || trimmed.starts_with('✕')
        || trimmed.starts_with('✗')
}

fn ends_block(trimmed: &str) -> bool {
    trimmed.starts_with("PASS ")
        || trimmed.starts_with("RUNS ")
        || trimmed.starts_with('✓')
        || trimmed.starts_with('√')
        || trimmed.starts_with('✔')
        || trimmed.starts_with("npm ERR!")
        || trimmed.starts_with("npm error")
        || trimmed.starts_with("ELIFECYCLE")
}

fn is_stack_noise(trimmed: &str) -> bool {
    trimmed.starts_with("at ")
        && (trimmed.contains("node_modules") || trimmed.contains("node:internal") || trimmed.contains("processTicksAndRejections"))
}

fn render_block(block: &[String]) -> Vec<String> {
    let mut lines: Vec<String> = block.iter().take(MAX_BLOCK_LINES).cloned().collect();
    if block.len() > MAX_BLOCK_LINES {
        lines.push(format!("  ... ({} more lines)", block.len() - MAX_BLOCK_LINES));
    }
    lines.push(String::new());
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    const JEST_PASS: &str = "> app@1.0.0 test\n> jest\n\nPASS src/a.test.js\n  ✓ adds (2 ms)\n  ✓ subtracts\nPASS src/b.test.js\n\nTest Suites: 2 passed, 2 total\nTests:       5 passed, 5 total\nSnapshots:   0 total\nTime:        1.2 s\nRan all test suites.\n";

    const JEST_FAIL: &str = "FAIL src/a.test.js\n  ✓ adds (2 ms)\n  ✕ subtracts (3 ms)\n\n  ● subtracts\n\n    expect(received).toBe(expected)\n\n    Expected: 1\n    Received: 2\n\n      at Object.<anonymous> (src/a.test.js:5:19)\n      at Promise.then.completed (node_modules/jest-circus/build/utils.js:298:28)\n\nTest Suites: 1 failed, 1 total\nTests:       1 failed, 1 passed, 2 total\nTime:        0.9 s\nnpm ERR! Test failed.  See above for more details.\n";

    #[::core::prelude::v1::test]
    fn passing_run_keeps_only_totals() {
        let text = filter(JEST_PASS, &CommandInfo::default()).unwrap();
        assert_eq!(
            text,
            "Test Suites: 2 passed, 2 total\nTests: 5 passed, 5 total\nSnapshots: 0 total\nTime: 1.2 s"
        );
    }

    #[::core::prelude::v1::test]
    fn failing_run_keeps_failure_block() {
        let text = filter(JEST_FAIL, &CommandInfo::default()).unwrap();
        assert!(text.contains("● subtracts"));
        assert!(text.contains("Expected: 1"));
        assert!(text.contains("at Object.<anonymous> (src/a.test.js:5:19)"));
        assert!(!text.contains("node_modules"));
        assert!(!text.contains("npm ERR!"));
        assert!(text.ends_with("Time: 0.9 s"));
    }

    #[::core::prelude::v1::test]
    fn vitest_totals() {
        let output = " ✓ src/a.test.ts (2 tests) 3ms\n\n Test Files  1 passed (1)\n      Tests  2 passed (2)\n   Duration  412ms\n";
        let text = filter(output, &CommandInfo::default()).unwrap();
        assert_eq!(text, "Test Files 1 passed (1)\nTests 2 passed (2)\nDuration 412ms");
    }

    #[::core::prelude::v1::test]
    fn unknown_output_is_not_claimed() {
        assert!(filter("sh: jest: command not found", &CommandInfo::default()).is_none());
    }
}
