//! Blocking git operations. Call from a background thread.

use std::path::{Path, PathBuf};

use crate::cli::{Branch, StatusReport, parse_branches, parse_status, run};

pub type OperationResult = Result<String, String>;

pub fn find_top(folder: &Path) -> Result<PathBuf, String> {
    let output = run(folder, ["rev-parse", "--show-toplevel"])?;
    Ok(PathBuf::from(output.trim()))
}

pub fn read_status(top: &Path) -> Result<StatusReport, String> {
    let output = run(top, ["--no-optional-locks", "status", "--porcelain=v2", "--branch", "-z", "--untracked-files=all"])?;
    Ok(parse_status(&output))
}

pub fn read_branches(top: &Path) -> Result<Vec<Branch>, String> {
    let output = run(top, ["branch", "--format=%(refname:short)%x1f%(HEAD)"])?;
    Ok(parse_branches(&output))
}

pub fn stage_all(top: &Path) -> OperationResult {
    run(top, ["add", "-A"]).map(|_| String::new())
}

pub fn commit(top: &Path, message: &str) -> OperationResult {
    run(top, ["commit", "-m", message]).map(|_| format!("Commit created: {message}"))
}

pub fn push(top: &Path, branch: &str, has_upstream: bool) -> OperationResult {
    let args: Vec<&str> = if has_upstream { vec!["push"] } else { vec!["push", "--set-upstream", "origin", branch] };
    run(top, args).map(|_| format!("Pushed {branch}"))
}

pub fn pull(top: &Path) -> OperationResult {
    match run(top, ["pull", "--ff-only"]) {
        Ok(output) if output.contains("Already up to date") => Ok("Already up to date".to_string()),
        Ok(_) => Ok("Pulled".to_string()),
        Err(message) if needs_merge(&message) => Err(diverged_error(top)),
        Err(message) => Err(message),
    }
}

fn diverged_error(top: &Path) -> String {
    let counts = run(top, ["rev-list", "--left-right", "--count", "@{upstream}...HEAD"]).ok();
    let mut numbers = counts.iter().flat_map(|text| text.split_whitespace()).filter_map(|count| count.parse::<u32>().ok());
    match (numbers.next(), numbers.next()) {
        (Some(behind), Some(ahead)) => format!("Branch diverged: {ahead} ahead, {behind} behind; rebase or merge first"),
        _ => "Branch diverged; rebase or merge first".to_string(),
    }
}

fn needs_merge(message: &str) -> bool {
    ["Not possible to fast-forward", "diverging branches", "divergent branches"].iter().any(|text| message.contains(text))
}

pub fn switch_branch(top: &Path, name: &str) -> OperationResult {
    run(top, ["switch", name]).map(|_| format!("Switched to {name}"))
}

pub fn create_branch(top: &Path, name: &str) -> OperationResult {
    run(top, ["check-ref-format", "--branch", name]).map_err(|_| format!("\"{name}\" is not a valid branch name"))?;
    run(top, ["switch", "-c", name]).map(|_| format!("Branch {name} created"))
}

fn has_head(top: &Path) -> bool {
    run(top, ["rev-parse", "--verify", "-q", "HEAD"]).is_ok()
}

/// Unified patch of all tracked changes (staged and unstaged) against HEAD.
pub fn working_diff(top: &Path) -> OperationResult {
    if has_head(top) {
        return run(top, ["--no-optional-locks", "diff", "HEAD", "--no-color"]);
    }
    run(top, ["--no-optional-locks", "diff", "--cached", "--no-color"])
}
