//! Shipping one agent thread's work from outside the git panel (multi work mode's Review tab): commit only
//! the files the thread changed, push its branch, and the facts those buttons need. Blocking; run off the UI thread.

use std::path::Path;

use crate::git_assist;
use crate::git_cli::run;
use crate::git_ops;

/// What the Review tab needs to know about a thread's folder.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RepoFacts {
    /// False when the folder is not in a git repo.
    pub is_repo: bool,
    pub branch: String,
    /// The branch a pull request goes into (`main` or `master`).
    pub base: String,
    pub github: bool,
    pub has_upstream: bool,
    /// Changed files (relative to the folder) git sees as not yet committed.
    pub uncommitted: Vec<String>,
}

pub fn repo_facts(folder: &Path) -> RepoFacts {
    if run(folder, ["rev-parse", "--is-inside-work-tree"]).is_err() {
        return RepoFacts::default();
    }
    let uncommitted = run(folder, ["status", "--porcelain", "--untracked-files=all", "--", "."])
        .unwrap_or_default()
        .lines()
        .filter_map(|line| line.get(3..))
        .map(|path| path.rsplit(" -> ").next().unwrap_or(path).trim_matches('"').to_string())
        .collect();
    RepoFacts {
        is_repo: true,
        branch: git_assist::current_branch(folder),
        base: git_assist::default_base_branch(folder),
        github: git_assist::remote_is_github(folder),
        has_upstream: run(folder, ["rev-parse", "--abbrev-ref", "--symbolic-full-name", "@{u}"]).is_ok(),
        uncommitted,
    }
}

/// Stages `paths` (relative to `folder`) and commits only them.
pub fn commit_paths(folder: &Path, paths: &[String], message: &str) -> Result<String, String> {
    if paths.is_empty() {
        return Err("Nothing to commit".to_string());
    }
    git_ops::stage(folder, paths)?;
    let mut args = vec!["commit".to_string(), "-m".to_string(), message.to_string(), "--".to_string()];
    args.extend(paths.iter().cloned());
    run(folder, args).map(|_| format!("Committed {} files", paths.len()))
}

pub fn push(folder: &Path, branch: &str, has_upstream: bool) -> Result<String, String> {
    git_ops::push(folder, branch, has_upstream)
}

/// "https://github.com/o/r/pull/42" → 42.
pub fn pr_number(url: &str) -> Option<u64> {
    url.trim_end_matches('/').rsplit('/').next()?.parse().ok()
}

#[cfg(test)]
mod tests {
    use super::pr_number;

    #[::core::prelude::v1::test]
    fn reads_the_pull_request_number() {
        assert_eq!(pr_number("https://github.com/o/r/pull/42"), Some(42));
        assert_eq!(pr_number("https://github.com/o/r/pull/42/"), Some(42));
        assert_eq!(pr_number("nope"), None);
    }
}
