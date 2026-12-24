//! Blocking git work. Every function here runs on a background thread, never on the UI thread.

use office::side_by_side::{SideRow, align_lines};
use std::path::{Path, PathBuf};

use crate::git_network::{diverged_message, explain_failure};
use crate::git_cli::{self, Branch, ChangedFile, Commit, CountsByPath, StatusReport, add_counts, parse_branches, parse_log, parse_numstat, parse_status, run};

pub type OperationResult = Result<String, String>;

#[derive(PartialEq)]
pub struct RepoSnapshot {
    pub top: PathBuf,
    pub status: StatusReport,
    pub counts: CountsByPath,
    pub branches: Vec<Branch>,
    pub commits: Option<Vec<Commit>>,
    pub in_progress: Option<InProgress>,
    pub stashes: Vec<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InProgress {
    Merge,
    Rebase,
}

pub fn read_snapshot(folder: &Path, with_history: bool) -> Option<RepoSnapshot> {
    let top = PathBuf::from(run(folder, ["rev-parse", "--show-toplevel"]).ok()?.trim());
    let status = parse_status(&run(&top, ["--no-optional-locks", "status", "--porcelain=v2", "--branch", "-z", "--untracked-files=all"]).ok()?);
    let mut counts = CountsByPath::new();
    for extra in [None, Some("--cached")] {
        let mut args = vec!["--no-optional-locks", "diff", "--numstat", "-z", "--no-renames"];
        args.extend(extra);
        add_counts(&mut counts, parse_numstat(&run(&top, args).unwrap_or_default()));
    }
    let branches = parse_branches(&run(&top, ["branch", "--format=%(refname:short)%x1f%(HEAD)"]).unwrap_or_default());
    let commits = with_history.then(|| read_history(&top));
    let in_progress = read_in_progress(&top);
    let stashes = stash_list(&top);
    Some(RepoSnapshot { top, status, counts, branches, commits, in_progress, stashes })
}

fn git_path_exists(top: &Path, name: &str) -> bool {
    run(top, ["rev-parse", "--git-path", name]).is_ok_and(|path| top.join(path.trim()).exists())
}

fn read_in_progress(top: &Path) -> Option<InProgress> {
    if git_path_exists(top, "rebase-merge") || git_path_exists(top, "rebase-apply") {
        return Some(InProgress::Rebase);
    }
    git_path_exists(top, "MERGE_HEAD").then_some(InProgress::Merge)
}

const HISTORY_LIMIT: &str = "2000";

pub fn read_history(top: &Path) -> Vec<Commit> {
    let output = run(top, ["log", "--pretty=format:%H%x1f%h%x1f%an%x1f%ar%x1f%s", "-n", HISTORY_LIMIT]);
    parse_log(&output.unwrap_or_default())
}

/// The commits that changed one file (repository-relative path), following renames, newest first.
pub fn read_file_history(top: &Path, path: &str) -> Vec<Commit> {
    let output = run(top, ["log", "--follow", "--pretty=format:%H%x1f%h%x1f%an%x1f%ar%x1f%s", "-n", "500", "--", path]);
    parse_log(&output.unwrap_or_default())
}

pub fn read_commit_files(top: &Path, hash: &str) -> Vec<(String, git_cli::LineCounts)> {
    let output = run(top, ["show", "--numstat", "-z", "--no-renames", "--format=", hash]);
    parse_numstat(&output.unwrap_or_default())
}

fn has_head(top: &Path) -> bool {
    run(top, ["rev-parse", "--verify", "-q", "HEAD"]).is_ok()
}

fn with_paths(mut args: Vec<String>, paths: &[String]) -> Vec<String> {
    args.push("--".to_string());
    args.extend(paths.iter().cloned());
    args
}

pub fn stage(top: &Path, paths: &[String]) -> OperationResult {
    run(top, with_paths(vec!["add".into(), "-A".into()], paths)).map(|_| String::new())
}

pub fn unstage(top: &Path, paths: &[String]) -> OperationResult {
    let args = if has_head(top) { vec!["reset".into(), "-q".into(), "HEAD".into()] } else { vec!["rm".into(), "--cached".into(), "-r".into(), "-q".into()] };
    run(top, with_paths(args, paths)).map(|_| String::new())
}

pub fn stage_all(top: &Path) -> OperationResult {
    run(top, ["add", "-A"]).map(|_| String::new())
}

pub fn unstage_all(top: &Path) -> OperationResult {
    unstage(top, &[".".to_string()])
}

pub fn discard(top: &Path, file: &ChangedFile) -> OperationResult {
    let path = vec![file.path.clone()];
    if file.untracked {
        return run(top, with_paths(vec!["clean".into(), "-fd".into()], &path)).map(|_| format!("Discarded {}", file.path));
    }
    if !has_head(top) || file.staged == Some(git_cli::ChangeKind::Added) {
        return run(top, with_paths(vec!["rm".into(), "-rf".into()], &path)).map(|_| format!("Discarded {}", file.path));
    }
    if let Some(original) = &file.original_path {
        run(top, with_paths(vec!["rm".into(), "-rf".into()], &path))?;
        return restore(top, original).map(|_| format!("Discarded {}", file.path));
    }
    restore(top, &file.path).map(|_| format!("Discarded {}", file.path))
}

fn restore(top: &Path, path: &str) -> OperationResult {
    run(top, ["restore", "--source=HEAD", "--staged", "--worktree", "--", path])
}

pub fn commit(top: &Path, summary: &str, description: &str) -> OperationResult {
    let mut args = vec!["commit".to_string(), "-m".to_string(), summary.to_string()];
    if !description.trim().is_empty() {
        args.extend(["-m".to_string(), description.trim().to_string()]);
    }
    run(top, args).map(|_| format!("Commit created: {summary}"))
}

pub fn fetch(top: &Path) -> OperationResult {
    run(top, ["fetch", "--prune"]).map(|_| "Fetched".to_string()).map_err(|message| explain_failure(top, message))
}

pub fn pull(top: &Path) -> OperationResult {
    match run(top, ["pull", "--ff-only"]) {
        Ok(output) if output.contains("Already up to date") => Ok("Already up to date".to_string()),
        Ok(_) => Ok("Pulled".to_string()),
        Err(message) if needs_merge(&message) => Err(diverged_error(top)),
        Err(message) => Err(explain_failure(top, message)),
    }
}

fn diverged_error(top: &Path) -> String {
    match ahead_behind(top) {
        Some((behind, ahead)) => diverged_message(ahead, behind),
        None => "Branch diverged; rebase or merge first".to_string(),
    }
}

fn needs_merge(message: &str) -> bool {
    ["Not possible to fast-forward", "diverging branches", "divergent branches"].iter().any(|text| message.contains(text))
}

pub fn merge_upstream(top: &Path) -> OperationResult {
    run(top, ["merge", "@{u}"]).map(|_| "Merged from origin".to_string())
}

pub fn abort(top: &Path, kind: InProgress) -> OperationResult {
    let (command, name) = if kind == InProgress::Rebase { ("rebase", "Rebase") } else { ("merge", "Merge") };
    run(top, [command, "--abort"]).map(|_| format!("{name} aborted"))
}

pub fn continue_operation(top: &Path, kind: InProgress) -> OperationResult {
    let args: [&str; 2] = if kind == InProgress::Rebase { ["rebase", "--continue"] } else { ["commit", "--no-edit"] };
    let mut git = git_cli::command(top);
    git.args(args).env("GIT_EDITOR", "true");
    let output = crate::git_timeout::output_within(git, crate::git_timeout::LOCAL_LIMIT)?;
    if output.status.success() {
        return Ok("Merge finished".to_string());
    }
    Err(git_cli::map_output(top, String::from_utf8_lossy(&output.stderr).trim().to_string()))
}

pub fn push(top: &Path, branch: &str, has_upstream: bool) -> OperationResult {
    let args: Vec<&str> = if has_upstream { vec!["push"] } else { vec!["push", "--set-upstream", "origin", branch] };
    run(top, args).map(|_| format!("Pushed {branch}")).map_err(|message| explain_failure(top, message))
}

pub fn stash_push(top: &Path, message: &str) -> OperationResult {
    run(top, ["stash", "push", "-u", "-m", message]).map(|output| {
        if output.contains("No local changes") { "Nothing to stash".to_string() } else { "Stashed changes".to_string() }
    })
}

pub fn stash_pop(top: &Path) -> OperationResult {
    run(top, ["stash", "pop"]).map(|_| "Restored stashed changes".to_string())
}

pub fn stash_ref(index: usize) -> String {
    format!("stash@{{{index}}}")
}

pub fn stash_apply(top: &Path, index: usize) -> OperationResult {
    run(top, ["stash".to_string(), "apply".to_string(), stash_ref(index)]).map(|_| format!("Applied {}", stash_ref(index)))
}

pub fn stash_pop_at(top: &Path, index: usize) -> OperationResult {
    run(top, ["stash".to_string(), "pop".to_string(), stash_ref(index)]).map(|_| format!("Popped {}", stash_ref(index)))
}

pub fn stash_drop(top: &Path, index: usize) -> OperationResult {
    run(top, ["stash".to_string(), "drop".to_string(), stash_ref(index)]).map(|_| format!("Dropped {}", stash_ref(index)))
}

pub fn stash_list(top: &Path) -> Vec<String> {
    run(top, ["stash", "list"]).map(|output| output.lines().map(str::to_string).collect()).unwrap_or_default()
}

#[allow(dead_code)] // backend ready; no button yet
pub fn discard_all(top: &Path) -> OperationResult {
    run(top, ["restore", "--staged", "--worktree", "."])?;
    run(top, ["clean", "-fd"]).map(|_| "Discarded all changes".to_string())
}

#[allow(dead_code)] // backend ready; no button yet
pub fn delete_branch(top: &Path, branch: &str, force: bool) -> OperationResult {
    let current = run(top, ["branch", "--show-current"])?;
    if current.trim() == branch { return Err(format!("Cannot delete current branch: {branch}")); }
    run(top, ["branch", if force { "-D" } else { "-d" }, branch]).map(|_| format!("Deleted branch {branch}"))
}

#[allow(dead_code)] // backend ready; no button yet
pub fn commit_and_push(top: &Path, message: &str, branch: &str, has_upstream: bool) -> OperationResult {
    commit(top, message, "")?;
    push(top, branch, has_upstream)
}

/// (behind, ahead) against the upstream.
pub fn ahead_behind(top: &Path) -> Option<(u32, u32)> {
    let output = run(top, ["rev-list", "--left-right", "--count", "@{upstream}...HEAD"]).ok()?;
    let mut counts = output.split_whitespace().filter_map(|count| count.parse::<u32>().ok());
    Some((counts.next()?, counts.next()?))
}

pub fn switch_branch(top: &Path, name: &str) -> OperationResult {
    run(top, ["switch", name]).map(|_| format!("Switched to {name}"))
}

pub fn create_branch(top: &Path, name: &str) -> OperationResult {
    run(top, ["check-ref-format", "--branch", name]).map_err(|_| format!("\"{name}\" is not a valid branch name"))?;
    run(top, ["switch", "-c", name]).map(|_| format!("Branch {name} created"))
}

pub fn undo_last_commit(top: &Path) -> OperationResult {
    run(top, ["reset", "--soft", "HEAD~1"]).map(|_| "Last commit undone, changes are staged".to_string())
}

pub fn init(folder: &Path) -> OperationResult {
    run(folder, ["init"]).map(|_| "Repository created".to_string())
}

fn file_at(top: &Path, revision: &str, path: &str) -> String {
    run(top, ["show", &format!("{revision}:{path}")]).map(|text| text.replace("\r\n", "\n")).unwrap_or_default()
}

pub fn working_diff(top: &Path, file: &ChangedFile) -> Vec<SideRow> {
    let base_path = file.original_path.as_deref().unwrap_or(&file.path);
    let base = if file.untracked { String::new() } else { file_at(top, "HEAD", base_path) };
    let current = std::fs::read_to_string(top.join(&file.path)).unwrap_or_default().replace("\r\n", "\n");
    align_lines(&base, &current)
}

pub fn commit_diff(top: &Path, hash: &str, path: &str) -> Vec<SideRow> {
    let before = file_at(top, &format!("{hash}^"), path);
    let after = file_at(top, hash, path);
    align_lines(&before, &after)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::sync::atomic::{AtomicU64, Ordering};

    static NEXT_REPO: AtomicU64 = AtomicU64::new(0);

    fn repo() -> (PathBuf, PathBuf) {
        let id = NEXT_REPO.fetch_add(1, Ordering::Relaxed);
        let root = std::env::temp_dir().join(format!("mirai-git-ops-{}-{id}", std::process::id()));
        let local = root.join("local");
        let remote = root.join("remote.git");
        fs::create_dir_all(&local).unwrap();
        fs::create_dir_all(&remote).unwrap();
        run(&local, ["init", "-b", "main"]).unwrap();
        run(&local, ["config", "user.name", "Test User"]).unwrap();
        run(&local, ["config", "user.email", "test@example.com"]).unwrap();
        fs::write(local.join("tracked.txt"), "base\n").unwrap();
        run(&local, ["add", "."]).unwrap();
        run(&local, ["commit", "-m", "initial"]).unwrap();
        run(&remote, ["init", "--bare"]).unwrap();
        run(&local, ["remote", "add", "origin", remote.to_str().unwrap()]).unwrap();
        run(&local, ["push", "-u", "origin", "main"]).unwrap();
        (local, root)
    }

    #[::core::prelude::v1::test]
    fn git_operations_work_with_a_remote() {
        let (top, root) = repo();
        assert_eq!(ahead_behind(&top), Some((0, 0)));
        fs::write(top.join("tracked.txt"), "local\n").unwrap();
        run(&top, ["add", "."]).unwrap();
        run(&top, ["commit", "-m", "local"]).unwrap();
        assert_eq!(ahead_behind(&top), Some((0, 1)));
        fs::write(top.join("tracked.txt"), "stash me\n").unwrap();
        stash_push(&top, "test stash").unwrap();
        assert_eq!(stash_list(&top).len(), 1);
        assert_eq!(stash_ref(2), "stash@{2}");
        stash_pop(&top).unwrap();
        assert_eq!(fs::read_to_string(top.join("tracked.txt")).unwrap().replace("\r\n", "\n"), "stash me\n");
        fs::write(top.join("tracked.txt"), "discard me\n").unwrap();
        fs::write(top.join("untracked.txt"), "remove me\n").unwrap();
        discard_all(&top).unwrap();
        assert_eq!(fs::read_to_string(top.join("tracked.txt")).unwrap().replace("\r\n", "\n"), "local\n");
        assert!(!top.join("untracked.txt").exists());
        run(&top, ["branch", "feature"]).unwrap();
        assert!(delete_branch(&top, "main", false).is_err());
        fs::write(top.join("tracked.txt"), "publish me\n").unwrap();
        run(&top, ["add", "tracked.txt"]).unwrap();
        commit_and_push(&top, "publish", "main", true).unwrap();
        assert_eq!(ahead_behind(&top), Some((0, 0)));
        fs::remove_dir_all(root).unwrap();
    }

    #[::core::prelude::v1::test]
    fn ahead_behind_is_none_without_upstream() {
        let id = NEXT_REPO.fetch_add(1, Ordering::Relaxed);
        let top = std::env::temp_dir().join(format!("mirai-git-no-upstream-{}-{id}", std::process::id()));
        fs::create_dir_all(&top).unwrap();
        run(&top, ["init", "-b", "main"]).unwrap();
        assert_eq!(ahead_behind(&top), None);
        fs::remove_dir_all(top).unwrap();
    }
}
