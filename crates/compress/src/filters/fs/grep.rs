//! `grep -n` / `rg -n` output (`path:line:text`) grouped by file, so each path is written once.
//! Nothing is dropped except for lines cut at 200 characters. Same grouping idea as RTK `system/search.rs`.

use crate::detect::CommandInfo;
use crate::text::truncate_chars;
use regex::Regex;
use std::sync::LazyLock;

const MAX_TEXT_CHARS: usize = 200;
const MIN_MATCH_SHARE_PERCENT: usize = 60;

static MATCH_LINE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^(.+?):(\d+):(.*)$").expect("valid grep match regex"));

pub fn filter(output: &str, _command: &CommandInfo) -> Option<String> {
    let mut groups: Vec<(String, Vec<String>)> = Vec::new();
    let mut matched = 0usize;
    let mut total = 0usize;

    for line in output.lines().filter(|line| !line.trim().is_empty()) {
        total += 1;
        let Some(captures) = MATCH_LINE.captures(line) else {
            add_raw_line(&mut groups, line);
            continue;
        };
        matched += 1;
        let text = format!("{}: {}", &captures[2], truncate_chars(captures[3].trim(), MAX_TEXT_CHARS));
        add_to_group(&mut groups, &captures[1], text);
    }
    if total == 0 || matched * 100 < total * MIN_MATCH_SHARE_PERCENT || groups.len() == matched {
        return None;
    }
    Some(render(&groups))
}

fn add_to_group(groups: &mut Vec<(String, Vec<String>)>, path: &str, text: String) {
    match groups.last_mut() {
        Some((last_path, entries)) if last_path == path => entries.push(text),
        _ => groups.push((path.to_string(), vec![text])),
    }
}

/// Context lines (`-A/-B/-C`) and separators are kept as they are, inside the group they follow.
fn add_raw_line(groups: &mut Vec<(String, Vec<String>)>, line: &str) {
    match groups.last_mut() {
        Some((_, entries)) => entries.push(line.to_string()),
        None => groups.push((String::new(), vec![line.to_string()])),
    }
}

fn render(groups: &[(String, Vec<String>)]) -> String {
    let mut lines = Vec::new();
    for (path, entries) in groups {
        if !path.is_empty() {
            lines.push(format!("{path} ({})", entries.len()));
        }
        lines.extend(entries.iter().map(|entry| format!("  {entry}")));
    }
    lines.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn groups_matches_per_file() {
        let output = "src/a.rs:10:fn main() {\nsrc/a.rs:22:    main();\nsrc/b.rs:3:// main entry\n";
        assert_eq!(
            filter(output, &CommandInfo::default()).unwrap(),
            "src/a.rs (2)\n  10: fn main() {\n  22: main();\nsrc/b.rs (1)\n  3: // main entry"
        );
    }

    #[::core::prelude::v1::test]
    fn windows_paths_work() {
        let output = "C:\\app\\a.rs:1:x\nC:\\app\\a.rs:2:y\n";
        assert_eq!(filter(output, &CommandInfo::default()).unwrap(), "C:\\app\\a.rs (2)\n  1: x\n  2: y");
    }

    #[::core::prelude::v1::test]
    fn one_match_per_file_gains_nothing() {
        assert!(filter("a.rs:1:x\nb.rs:2:y\n", &CommandInfo::default()).is_none());
    }

    #[::core::prelude::v1::test]
    fn plain_lines_are_not_claimed() {
        assert!(filter("just\nsome text\n", &CommandInfo::default()).is_none());
    }
}
