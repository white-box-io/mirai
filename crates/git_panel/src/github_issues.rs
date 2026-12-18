//! GitHub issue queries and compact prompts for issue worktrees.

use std::path::Path;
use std::process::Output;

use serde::Deserialize;

use crate::git_assist::{gh_command, gh_ready};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum IssueState {
    Open,
    Closed,
}

impl IssueState {
    fn as_str(self) -> &'static str {
        match self {
            Self::Open => "open",
            Self::Closed => "closed",
        }
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
pub struct GithubIssue {
    pub number: u64,
    pub title: String,
    #[serde(default)]
    pub body: String,
    #[serde(default)]
    pub labels: Vec<IssueLabel>,
    pub url: String,
    #[serde(default)]
    pub author: Option<IssueAuthor>,
    #[serde(rename = "updatedAt", default)]
    pub updated_at: String,
    #[serde(default)]
    pub assignees: Vec<IssueAuthor>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
pub struct IssueLabel {
    pub name: String,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
pub struct IssueAuthor {
    pub login: String,
}

/// Lists issues using GitHub CLI. Call from a background thread.
pub fn list_issues(top: &Path, state: IssueState, search: &str, limit: usize) -> Result<Vec<GithubIssue>, String> {
    gh_ready()?;
    let limit = limit.clamp(1, 1000).to_string();
    let mut command = gh_command();
    command.current_dir(top).args([
        "issue", "list", "--json", "number,title,body,labels,url,author,updatedAt,assignees", "--state", state.as_str(), "--limit",
        &limit,
    ]);
    let search = search.trim();
    if !search.is_empty() {
        command.args(["--search", search]);
    }
    parse_issues(command.output().map_err(|error| format!("could not start gh: {error}"))?)
}

fn parse_issues(output: Output) -> Result<Vec<GithubIssue>, String> {
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        let stdout = String::from_utf8_lossy(&output.stdout).trim().to_string();
        return Err(if stderr.is_empty() { stdout } else { stderr });
    }
    serde_json::from_slice(&output.stdout).map_err(|error| format!("could not parse gh issue list: {error}"))
}

/// Makes a stable ASCII branch name no longer than 40 characters.
pub fn issue_branch(number: u64, title: &str) -> String {
    let mut slug = String::new();
    let mut separator = false;
    for ch in title.chars() {
        if ch.is_ascii_alphanumeric() {
            if separator && !slug.is_empty() {
                slug.push('-');
            }
            slug.push(ch.to_ascii_lowercase());
            separator = false;
        } else {
            separator = true;
        }
    }
    let prefix = format!("issue/{number}-");
    let available = 40usize.saturating_sub(prefix.len());
    slug.truncate(available);
    while slug.ends_with('-') {
        slug.pop();
    }
    if slug.is_empty() {
        return format!("issue/{number}");
    }
    format!("{prefix}{slug}")
}

/// Formats the issue into the first message for its worktree thread.
pub fn issue_prompt(issue: &GithubIssue) -> String {
    let labels = issue.labels.iter().map(|label| label.name.as_str()).collect::<Vec<_>>().join(", ");
    let body = cap_chars(&issue.body, 6_000);
    format!(
        "GitHub issue #{}: {}\nURL: {}\nLabels: {}\n\n{}\n\nWhen done, commit with \"Fixes #{}\" in the message.",
        issue.number, issue.title, issue.url, labels, body, issue.number
    )
}

fn cap_chars(text: &str, limit: usize) -> &str {
    match text.char_indices().nth(limit) {
        Some((index, _)) => &text[..index],
        None => text,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_issue_json_fixture() {
        let fixture = r#"[{"number":12,"title":"Fix it","body":"Details","labels":[{"name":"bug"}],"url":"https://github.com/a/b/issues/12","author":{"login":"alice"},"updatedAt":"2026-12-18T00:00:00Z","assignees":[{"login":"bob"}]}]"#;
        let issues: Vec<GithubIssue> = serde_json::from_str(fixture).unwrap();
        assert_eq!(issues[0].number, 12);
        assert_eq!(issues[0].labels[0].name, "bug");
        assert_eq!(issues[0].assignees[0].login, "bob");
    }

    #[test]
    fn branch_names_are_ascii_and_capped() {
        assert_eq!(issue_branch(123, "Hello 世界 World"), "issue/123-hello-world");
        assert_eq!(issue_branch(7, ""), "issue/7");
        assert_eq!(issue_branch(123, &"Long title ".repeat(20)).len(), 40);
        assert!(issue_branch(4, "Crème brûlée").is_ascii());
    }

    #[test]
    fn prompt_caps_body_at_character_boundary() {
        let issue = GithubIssue {
            number: 3,
            title: "T".into(),
            body: format!("{}é", "a".repeat(6_000)),
            labels: vec![],
            url: "https://example.test/3".into(),
            author: None,
            updated_at: String::new(),
            assignees: vec![],
        };
        let prompt = issue_prompt(&issue);
        assert!(prompt.contains(&"a".repeat(6_000)));
        assert!(!prompt.contains('é'));
        assert!(prompt.contains("When done, commit with \"Fixes #3\" in the message."));
    }
}
