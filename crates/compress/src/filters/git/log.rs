//! Default `git log` to one header line per commit plus up to 3 message lines.
//! Same shape as RTK `filter_log_output`: `hash subject (date) <author>`.

use crate::detect::CommandInfo;

const MAX_BODY_LINES: usize = 3;
const SHORT_HASH_LENGTH: usize = 7;

pub fn filter(output: &str, _command: &CommandInfo) -> Option<String> {
    if !output.starts_with("commit ") || output.contains("\ndiff --") {
        return None;
    }
    let commits = parse_commits(output);
    if commits.is_empty() {
        return None;
    }
    Some(commits.iter().map(render_commit).collect::<Vec<_>>().join("\n"))
}

#[derive(Default)]
struct Commit {
    hash: String,
    decoration: String,
    author: String,
    date: String,
    message: Vec<String>,
}

fn parse_commits(output: &str) -> Vec<Commit> {
    let mut commits: Vec<Commit> = Vec::new();
    for line in output.lines() {
        if let Some(rest) = line.strip_prefix("commit ") {
            commits.push(start_commit(rest));
        } else if let Some(commit) = commits.last_mut() {
            add_line(commit, line);
        }
    }
    commits
}

fn start_commit(rest: &str) -> Commit {
    let (hash, decoration) = match rest.split_once(' ') {
        Some((hash, decoration)) => (hash, decoration.trim()),
        None => (rest.trim(), ""),
    };
    Commit {
        hash: hash.chars().take(SHORT_HASH_LENGTH).collect(),
        decoration: decoration.to_string(),
        ..Commit::default()
    }
}

fn add_line(commit: &mut Commit, line: &str) {
    if let Some(author) = line.strip_prefix("Author:") {
        commit.author = author_name(author.trim());
    } else if let Some(date) = line.strip_prefix("Date:") {
        commit.date = short_date(date.trim());
    } else if is_message_line(line) {
        commit.message.push(line.trim().to_string());
    }
}

fn is_message_line(line: &str) -> bool {
    let indented = line.starts_with("    ") || line.starts_with('\t');
    indented && !line.trim().is_empty()
}

fn author_name(author: &str) -> String {
    author.split(" <").next().unwrap_or(author).to_string()
}

/// `Mon Dec 1 10:00:00 2026 +0100` becomes `Dec 1 2026`. Other formats are kept as they are.
fn short_date(date: &str) -> String {
    let words: Vec<&str> = date.split_whitespace().collect();
    let is_default_format = words.len() == 6 && words[3].contains(':');
    if is_default_format {
        format!("{} {} {}", words[1], words[2], words[4])
    } else {
        date.to_string()
    }
}

fn render_commit(commit: &Commit) -> String {
    let subject = commit.message.first().map(String::as_str).unwrap_or("");
    let decoration = if commit.decoration.is_empty() { String::new() } else { format!(" {}", commit.decoration) };
    let mut text = format!("{}{} {} ({}) <{}>", commit.hash, decoration, subject, commit.date, commit.author);

    let body: Vec<&String> = commit
        .message
        .iter()
        .skip(1)
        .filter(|line| !line.starts_with("Signed-off-by:") && !line.starts_with("Co-authored-by:"))
        .collect();
    for line in body.iter().take(MAX_BODY_LINES) {
        text.push_str("\n  ");
        text.push_str(line);
    }
    if body.len() > MAX_BODY_LINES {
        text.push_str(&format!("\n  [+{} lines omitted]", body.len() - MAX_BODY_LINES));
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    const LOG: &str = "commit 0123456789abcdef0123456789abcdef01234567 (HEAD -> main, origin/main)\nAuthor: Ann Lee <ann@example.com>\nDate:   Mon Dec 1 10:00:00 2026 +0100\n\n    Fix the parser\n\n    It crashed on empty input.\n    Added a test.\n\n    Signed-off-by: Ann Lee <ann@example.com>\n\ncommit fedcba9876543210fedcba9876543210fedcba98\nAuthor: Bob <bob@example.com>\nDate:   Sun Nov 30 09:00:00 2026 +0000\n\n    Initial commit\n";

    #[::core::prelude::v1::test]
    fn one_header_per_commit() {
        let text = filter(LOG, &CommandInfo::default()).unwrap();
        assert_eq!(
            text,
            "0123456 (HEAD -> main, origin/main) Fix the parser (Dec 1 2026) <Ann Lee>\n  It crashed on empty input.\n  Added a test.\nfedcba9 Initial commit (Nov 30 2026) <Bob>"
        );
    }

    #[::core::prelude::v1::test]
    fn oneline_and_patch_logs_are_left_alone() {
        assert!(filter("abc1234 Fix\ndef5678 Add\n", &CommandInfo::default()).is_none());
        let with_patch = format!("{LOG}\ndiff --git a/x b/x\n");
        assert!(filter(&with_patch, &CommandInfo::default()).is_none());
    }
}
