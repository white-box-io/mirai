//! Shipping one agent thread's work from outside the git panel (multi work mode's Review tab): commit only
//! the files the thread changed, push its branch, and the facts those buttons need. Blocking; run off the UI thread.

use std::path::Path;

use crate::branch_merge::{MergeError, merge_branch};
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
    /// When the folder is a linked worktree: the main project's folder and the branch checked out there.
    pub main_folder: Option<String>,
    pub main_branch: String,
}

/// The main project of a linked worktree (the folder that holds the shared `.git`); None for a normal checkout.
pub fn repo_top(folder: &Path) -> Option<std::path::PathBuf> {
    run(folder, ["rev-parse", "--show-toplevel"]).ok().map(|top| std::path::PathBuf::from(top.trim()))
}

pub fn main_project_of(folder: &Path) -> Option<std::path::PathBuf> {
    let own = run(folder, ["rev-parse", "--path-format=absolute", "--git-dir"]).ok()?;
    let common = run(folder, ["rev-parse", "--path-format=absolute", "--git-common-dir"]).ok()?;
    let (own, common) = (std::path::PathBuf::from(own.trim()), std::path::PathBuf::from(common.trim()));
    (own != common).then(|| common.parent().map(Path::to_path_buf)).flatten()
}

pub fn repo_facts(folder: &Path) -> RepoFacts {
    if run(folder, ["rev-parse", "--is-inside-work-tree"]).is_err() {
        return RepoFacts::default();
    }
    let main = main_project_of(folder);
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
        main_branch: main.as_deref().map(git_assist::current_branch).unwrap_or_default(),
        main_folder: main.map(|main| main.to_string_lossy().into_owned()),
    }
}

/// `mirai/fix-the-tabs-3fa1`: the first words of the task and a short random part, so two never clash.
pub fn worktree_branch_name(task: &str) -> String {
    let slug: String = task.to_lowercase().chars().map(|letter| if letter.is_ascii_alphanumeric() { letter } else { ' ' }).collect();
    let words: Vec<&str> = slug.split_whitespace().take(4).collect();
    let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|elapsed| elapsed.subsec_nanos()).unwrap_or_default();
    let suffix = format!("{:04x}", nanos & 0xffff);
    if words.is_empty() { format!("mirai/{suffix}") } else { format!("mirai/{}-{suffix}", words.join("-")) }
}

/// A new worktree for a thread, made the same way as the main window's New worktree.
pub fn new_worktree(project: &Path, task: &str) -> Result<(std::path::PathBuf, String), String> {
    let branch = worktree_branch_name(task);
    crate::add_worktree(project, &branch).map(|folder| (folder, branch))
}

/// Merges a worktree's branch into the branch checked out in the main project (`merge --no-ff`). Refuses when
/// the main project has uncommitted changes in the same files. Never pushes.
pub fn merge_into_main(main_folder: &Path, main_branch: &str, branch: &str, title: &str) -> Result<String, String> {
    let message = format!("Merge {branch}: {title}");
    merge_branch(main_folder, main_branch, branch, &message).map_err(|error| match error {
        MergeError::UncommittedOverlap(files) => format!("{} has uncommitted changes in {}; commit or stash them first", main_branch, files.join(", ")),
        MergeError::Git(message) => message,
    })
}

/// Removes the worktree folder (git refuses while it has uncommitted changes) and its branch when merged.
pub fn remove_worktree(main_folder: &Path, worktree: &Path, branch: &str) -> Result<String, String> {
    let worktree_text = worktree.to_string_lossy().into_owned();
    run(main_folder, ["worktree", "remove", worktree_text.as_str()])?;
    match run(main_folder, ["branch", "-d", branch]) {
        Ok(_) => Ok(format!("Removed the worktree and {branch}")),
        Err(_) => Ok(format!("Removed the worktree; kept {branch} because it is not merged")),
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
    use super::{pr_number, worktree_branch_name};

    #[::core::prelude::v1::test]
    fn branch_names_come_from_the_task() {
        let name = worktree_branch_name("Fix the tabs, closing!");
        assert!(name.starts_with("mirai/fix-the-tabs-closing-"), "{name}");
        assert!(worktree_branch_name("???").starts_with("mirai/"));
    }

    #[::core::prelude::v1::test]
    fn reads_the_pull_request_number() {
        assert_eq!(pr_number("https://github.com/o/r/pull/42"), Some(42));
        assert_eq!(pr_number("https://github.com/o/r/pull/42/"), Some(42));
        assert_eq!(pr_number("nope"), None);
    }
}
