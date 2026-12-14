//! `ruff check` text output: issues grouped by file, with the most common rules counted.
//! RTK reads ruff as JSON; agents run it with the default format, so this reads the text.

use crate::detect::CommandInfo;
use crate::text::truncate_chars;
use regex::Regex;
use std::collections::BTreeMap;
use std::sync::LazyLock;

const MAX_MESSAGE_CHARS: usize = 140;
const TOP_RULES_SHOWN: usize = 5;

static CONCISE_LINE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^(.+?):(\d+):(\d+): ([A-Z]+\d+) (?:\[\*\] )?(.+)$").expect("valid ruff concise regex")
});
static FULL_HEADLINE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^([A-Z]+\d+) (?:\[\*\] )?(.+)$").expect("valid ruff headline regex"));
static FULL_LOCATION: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^\s*--> (.+?):(\d+):(\d+)$").expect("valid ruff location regex"));

struct Issue {
    file: String,
    line: String,
    code: String,
    message: String,
}

pub fn filter(output: &str, _command: &CommandInfo) -> Option<String> {
    let mut issues = parse_concise(output);
    if issues.is_empty() {
        issues = parse_full(output);
    }
    if issues.is_empty() {
        return output.contains("All checks passed!").then(|| "Ruff: No issues found".to_string());
    }
    Some(render(&issues))
}

fn parse_concise(output: &str) -> Vec<Issue> {
    output
        .lines()
        .filter_map(|line| {
            let captures = CONCISE_LINE.captures(line)?;
            Some(Issue {
                file: captures[1].to_string(),
                line: format!("{}:{}", &captures[2], &captures[3]),
                code: captures[4].to_string(),
                message: captures[5].to_string(),
            })
        })
        .collect()
}

fn parse_full(output: &str) -> Vec<Issue> {
    let mut issues = Vec::new();
    let mut pending: Option<(String, String)> = None;
    for line in output.lines() {
        if let Some(captures) = FULL_LOCATION.captures(line) {
            if let Some((code, message)) = pending.take() {
                issues.push(Issue {
                    file: captures[1].to_string(),
                    line: format!("{}:{}", &captures[2], &captures[3]),
                    code,
                    message,
                });
            }
        } else if let Some(captures) = FULL_HEADLINE.captures(line) {
            pending = Some((captures[1].to_string(), captures[2].to_string()));
        }
    }
    issues
}

fn render(issues: &[Issue]) -> String {
    let mut by_file: BTreeMap<&str, Vec<&Issue>> = BTreeMap::new();
    let mut rule_counts: BTreeMap<&str, usize> = BTreeMap::new();
    for issue in issues {
        by_file.entry(issue.file.as_str()).or_default().push(issue);
        *rule_counts.entry(issue.code.as_str()).or_insert(0) += 1;
    }

    let mut lines = vec![format!("Ruff: {} issues in {} files", issues.len(), by_file.len())];
    if rule_counts.len() > 1 {
        lines.push(top_rules_line(&rule_counts));
    }
    for (file, entries) in by_file {
        lines.push(format!("{file} ({})", entries.len()));
        for issue in entries {
            lines.push(format!("  {} {} {}", issue.line, issue.code, truncate_chars(&issue.message, MAX_MESSAGE_CHARS)));
        }
    }
    lines.join("\n")
}

fn top_rules_line(rule_counts: &BTreeMap<&str, usize>) -> String {
    let mut counts: Vec<(&str, usize)> = rule_counts.iter().map(|(code, count)| (*code, *count)).collect();
    counts.sort_by_key(|(code, count)| (std::cmp::Reverse(*count), *code));
    let shown: Vec<String> = counts.iter().take(TOP_RULES_SHOWN).map(|(code, count)| format!("{code} ({count}x)")).collect();
    format!("Top rules: {}", shown.join(", "))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn concise_format() {
        let output = "src/a.py:1:8: F401 [*] `os` imported but unused\nsrc/a.py:9:1: E501 Line too long (120 > 88)\nsrc/b.py:2:5: F401 `sys` imported but unused\nFound 3 errors.\n[*] 2 fixable with the `--fix` option.\n";
        let expected = "Ruff: 3 issues in 2 files\nTop rules: F401 (2x), E501 (1x)\nsrc/a.py (2)\n  1:8 F401 `os` imported but unused\n  9:1 E501 Line too long (120 > 88)\nsrc/b.py (1)\n  2:5 F401 `sys` imported but unused";
        assert_eq!(filter(output, &CommandInfo::default()).unwrap(), expected);
    }

    #[::core::prelude::v1::test]
    fn full_format() {
        let output = "F401 [*] `os` imported but unused\n --> src/a.py:1:8\n  |\n1 | import os\n  |        ^^\n  |\nhelp: Remove unused import: `os`\n\nFound 1 error.\n";
        assert_eq!(
            filter(output, &CommandInfo::default()).unwrap(),
            "Ruff: 1 issues in 1 files\nsrc/a.py (1)\n  1:8 F401 `os` imported but unused"
        );
    }

    #[::core::prelude::v1::test]
    fn clean_and_unknown() {
        assert_eq!(filter("All checks passed!\n", &CommandInfo::default()).unwrap(), "Ruff: No issues found");
        assert!(filter("error: unexpected argument", &CommandInfo::default()).is_none());
    }
}
