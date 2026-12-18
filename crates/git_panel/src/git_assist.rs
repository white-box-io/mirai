//! Blocking helpers for the AI commit message and the pull request flow. Run them off the UI thread.

use std::path::Path;
use std::process::{Command, Stdio};

use crate::git_cli::run;

/// How much diff text goes to the model; the rest of the files are only listed.
const DIFF_BUDGET_BYTES: usize = 30_000;

fn cap_text(text: &str, limit: usize) -> &str {
    if text.len() <= limit {
        return text;
    }
    let mut end = limit;
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    &text[..end]
}

/// The diff of the ticked files against HEAD, cut at the budget, then the names of files that did not fit.
pub fn diff_of_paths(top: &Path, paths: &[String]) -> String {
    let mut text = String::new();
    let mut left_out: Vec<&str> = Vec::new();
    for path in paths {
        let remaining = DIFF_BUDGET_BYTES.saturating_sub(text.len());
        let diff = file_diff(top, path);
        if diff.len() > remaining {
            left_out.push(path);
            continue;
        }
        text.push_str(&diff);
    }
    if !left_out.is_empty() {
        text.push_str(&format!("\nFiles changed (diff left out, too large):\n{}\n", left_out.join("\n")));
    }
    text
}

fn file_diff(top: &Path, path: &str) -> String {
    let tracked = run(top, ["diff", "HEAD", "--no-color", "--", path]).unwrap_or_default();
    if !tracked.is_empty() {
        return tracked;
    }
    let content = std::fs::read(top.join(path)).map(|bytes| String::from_utf8_lossy(&bytes).into_owned()).unwrap_or_default();
    format!("New file {path}:\n{}\n", cap_text(&content, 4_000))
}

/// Commit subjects and the diff of the current branch against `base`.
pub fn branch_changes(top: &Path, base: &str) -> String {
    let range = format!("{base}...HEAD");
    let commits = run(top, ["log", "--format=- %s", &format!("{base}..HEAD")]).unwrap_or_default();
    let diff = run(top, ["diff", "--no-color", &range]).unwrap_or_default();
    let stat = run(top, ["diff", "--stat", &range]).unwrap_or_default();
    let mut text = format!("Commits:\n{commits}\nFiles:\n{stat}\n");
    let room = DIFF_BUDGET_BYTES.saturating_sub(text.len());
    text.push_str(cap_text(&diff, room));
    text
}

pub fn current_branch(top: &Path) -> String {
    run(top, ["rev-parse", "--abbrev-ref", "HEAD"]).unwrap_or_default().trim().to_string()
}

pub fn last_commit_subject(top: &Path) -> String {
    run(top, ["log", "-1", "--format=%s"]).unwrap_or_default().trim().to_string()
}

/// `main` or `master` (whichever the remote calls its default), else the first of them that exists.
pub fn default_base_branch(top: &Path) -> String {
    if let Ok(head) = run(top, ["symbolic-ref", "--short", "refs/remotes/origin/HEAD"])
        && let Some(name) = head.trim().strip_prefix("origin/")
    {
        return name.to_string();
    }
    let exists = |name: &str| run(top, ["rev-parse", "--verify", "--quiet", &format!("refs/remotes/origin/{name}")]).is_ok();
    ["main", "master"].into_iter().find(|name| exists(name)).unwrap_or("main").to_string()
}

pub fn remote_is_github(top: &Path) -> bool {
    run(top, ["remote", "get-url", "origin"]).is_ok_and(|url| url.contains("github.com"))
}

pub(crate) fn gh_command() -> Command {
    let mut command = Command::new("gh");
    command.stdin(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt as _;
        command.creation_flags(0x0800_0000);
    }
    command
}

/// Ok when `gh` is installed and logged in; else one line saying what is missing.
pub fn gh_ready() -> Result<(), String> {
    match gh_command().args(["auth", "status"]).output() {
        Err(_) => Err("Install the GitHub CLI (gh) to create pull requests".to_string()),
        Ok(output) if output.status.success() => Ok(()),
        Ok(_) => Err("Run `gh auth login` to create pull requests".to_string()),
    }
}

/// Runs `gh pr create`; returns the pull request URL.
pub fn create_pull_request(top: &Path, base: &str, title: &str, body: &str, draft: bool) -> Result<String, String> {
    let mut command = gh_command();
    command.current_dir(top).args(["pr", "create", "--base", base, "--title", title, "--body", body]);
    if draft {
        command.arg("--draft");
    }
    let output = command.output().map_err(|error| format!("could not start gh: {error}"))?;
    let stdout = String::from_utf8_lossy(&output.stdout);
    if output.status.success() {
        return stdout.lines().rev().find(|line| line.starts_with("http")).map(str::to_string).ok_or_else(|| "gh finished but sent no URL".to_string());
    }
    let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
    Err(if stderr.is_empty() { stdout.trim().to_string() } else { stderr })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn cap_keeps_char_boundaries() {
        assert_eq!(cap_text("aé", 2), "a");
        assert_eq!(cap_text("abc", 10), "abc");
    }
}
