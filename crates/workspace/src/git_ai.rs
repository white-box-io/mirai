//! Model calls for the git drawers: commit message, pull request text, one conflict hunk. All blocking.

use std::path::Path;

const COMMIT_TOKENS: u32 = 500;
const PR_TOKENS: u32 = 900;
const HUNK_TOKENS: u32 = 1500;
const CONTEXT_LINES: usize = 6;

fn ask(prompt: &str, max_tokens: u32) -> Result<String, String> {
    agent::api_keys::ask(prompt, max_tokens).map_err(|error| error.to_string())
}

/// Splits a reply into the first line and the rest. Quotes and a leading "Summary:" label are dropped.
pub fn split_summary_and_body(reply: &str) -> (String, String) {
    let cleaned = strip_fences(reply);
    let (first, rest) = cleaned.split_once('\n').unwrap_or((cleaned.as_str(), ""));
    let summary = first.trim().trim_start_matches("Summary:").trim().trim_matches(['"', '`']).to_string();
    (summary, rest.trim().to_string())
}

/// The text inside a ``` fence when the whole reply is one; else the reply as it is.
pub fn strip_fences(reply: &str) -> String {
    let trimmed = reply.trim();
    let Some(inner) = trimmed.strip_prefix("```") else { return trimmed.to_string() };
    let inner = inner.split_once('\n').map_or("", |(_, code)| code);
    inner.trim_end().strip_suffix("```").unwrap_or(inner).trim_end().to_string()
}

pub fn commit_message(top: &Path, paths: &[String]) -> Result<String, String> {
    let diff = git_panel::git_assist::diff_of_paths(top, paths);
    let prompt = format!(
        "Write a git commit message for this diff.\n\
         Line 1: a conventional commit summary (type(scope): what changed), max 72 characters, imperative mood.\n\
         Then a blank line and a short body of 1 to 4 lines or bullets saying why, only if useful.\n\
         Reply with the message only: no quotes, no code fences, no preamble.\n\nFiles: {}\n\nDiff:\n{diff}",
        paths.join(", ")
    );
    let reply = ask(&prompt, COMMIT_TOKENS)?;
    let (summary, body) = split_summary_and_body(&reply);
    Ok(if body.is_empty() { summary } else { format!("{summary}\n\n{body}") })
}

pub fn pull_request_body(top: &Path, base: &str) -> Result<String, String> {
    let changes = git_panel::git_assist::branch_changes(top, base);
    let prompt = format!(
        "Write a pull request description for these changes.\n\
         Use a short summary paragraph, then a bullet list of the main changes. No headings, no preamble.\n\
         Reply with the description only.\n\n{changes}"
    );
    ask(&prompt, PR_TOKENS).map(|reply| strip_fences(&reply))
}

/// A proposed merge of one conflict hunk: the code that should replace the whole marker block.
pub fn resolve_hunk(path: &str, before: &str, ours: &str, theirs: &str, after: &str) -> Result<String, String> {
    let prompt = format!(
        "Resolve a git merge conflict in the file {path}. Merge both sides, keeping the intent of each.\n\
         Reply with only the final code that replaces the conflict block: no markers, no explanation, no code fences.\n\n\
         Code before the conflict:\n{}\n\nOURS:\n{ours}\nTHEIRS:\n{theirs}\n\nCode after the conflict:\n{}\n",
        last_lines(before, CONTEXT_LINES),
        first_lines(after, CONTEXT_LINES)
    );
    let reply = strip_fences(&ask(&prompt, HUNK_TOKENS)?);
    Ok(if reply.ends_with('\n') { reply } else { format!("{reply}\n") })
}

pub fn last_lines(text: &str, count: usize) -> String {
    let lines: Vec<&str> = text.lines().collect();
    lines[lines.len().saturating_sub(count)..].join("\n")
}

pub fn first_lines(text: &str, count: usize) -> String {
    text.lines().take(count).collect::<Vec<_>>().join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn summary_and_body_split() {
        let (summary, body) = split_summary_and_body("\"feat: add x\"\n\n- one\n- two");
        assert_eq!(summary, "feat: add x");
        assert_eq!(body, "- one\n- two");
    }

    #[::core::prelude::v1::test]
    fn fences_come_off() {
        assert_eq!(strip_fences("```rust\nlet a = 1;\n```"), "let a = 1;");
        assert_eq!(strip_fences("plain"), "plain");
    }
}
