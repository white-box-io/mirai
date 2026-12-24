//! Merging a worktree's branch into the main project without overwriting uncommitted work. Never pushes.
//! Every function is blocking: call it off the UI thread.

use std::path::Path;

use crate::git_cli;

const FALLBACK_IDENTITY: [&str; 4] = ["-c", "user.name=Mirai", "-c", "user.email=mirai@localhost"];

#[derive(Debug, PartialEq, Eq)]
pub enum MergeError {
    /// Files the branch changed that also have uncommitted changes in the main working tree.
    UncommittedOverlap(Vec<String>),
    Git(String),
}

fn identity_args(folder: &Path) -> Vec<String> {
    let has_name = git_cli::run(folder, ["config", "user.name"]).is_ok_and(|name| !name.trim().is_empty());
    if has_name { Vec::new() } else { FALLBACK_IDENTITY.iter().map(|part| part.to_string()).collect() }
}

fn parse_paths_z(output: &str) -> Vec<String> {
    output.split('\0').filter(|path| !path.is_empty()).map(String::from).collect()
}

/// Paths with uncommitted changes (from `status --porcelain -z`, renames off).
fn parse_porcelain_z(output: &str) -> Vec<String> {
    output.split('\0').filter(|record| record.len() > 3).map(|record| record[3..].to_string()).collect()
}

/// Files in both lists, slashes compared as `/`.
fn overlapping_files(changed: &[String], dirty: &[String]) -> Vec<String> {
    let same = |left: &str, right: &str| left.replace('\\', "/") == right.replace('\\', "/");
    changed.iter().filter(|path| dirty.iter().any(|other| same(path, other))).cloned().collect()
}

/// Files `branch` changed since `base` that also have uncommitted changes in the main working tree.
fn conflicting_files(project: &Path, base: &str, branch: &str) -> Result<Vec<String>, String> {
    let changed = git_cli::run(project, ["diff", "--name-only", "-z", "--no-renames", base, branch])?;
    let dirty = git_cli::run(project, ["-c", "status.renames=false", "status", "--porcelain", "-z", "--untracked-files=all"])?;
    Ok(overlapping_files(&parse_paths_z(&changed), &parse_porcelain_z(&dirty)))
}

/// Merges `branch` into the current branch (`merge --no-ff`). Refuses when the main working tree has
/// uncommitted changes in the same files.
pub fn merge_branch(project: &Path, base: &str, branch: &str, message: &str) -> Result<String, MergeError> {
    let overlap = conflicting_files(project, base, branch).map_err(MergeError::Git)?;
    if !overlap.is_empty() {
        return Err(MergeError::UncommittedOverlap(overlap));
    }
    let mut args = identity_args(project);
    args.extend(["merge", "--no-ff", "-m", message, branch].map(String::from));
    match git_cli::run(project, args) {
        Ok(_) => Ok(format!("Merged {branch}")),
        Err(error) => {
            let _ = git_cli::run(project, ["merge", "--abort"]);
            Err(MergeError::Git(format!("merge failed: {error}")))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn git(folder: &Path, args: &[&str]) -> String {
        git_cli::run(folder, args.iter().copied()).unwrap_or_else(|error| panic!("git {args:?} failed: {error}"))
    }

    fn temp_repo(label: &str) -> PathBuf {
        let folder = std::env::temp_dir().join(format!("mirai-merge-test-{label}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        git(&folder, &["init", "-q"]);
        git(&folder, &["config", "user.name", "Test"]);
        git(&folder, &["config", "user.email", "test@example.com"]);
        std::fs::write(folder.join("a.txt"), "one\n").unwrap();
        git(&folder, &["add", "-A"]);
        git(&folder, &["commit", "-q", "-m", "first"]);
        folder
    }

    #[::core::prelude::v1::test]
    fn finds_the_files_both_sides_changed() {
        assert_eq!(parse_porcelain_z(" M a.txt\0?? new dir/b.txt\0"), vec!["a.txt".to_string(), "new dir/b.txt".to_string()]);
        assert_eq!(parse_paths_z("a.txt\0new dir/b.txt\0"), vec!["a.txt".to_string(), "new dir/b.txt".to_string()]);
        let changed = vec!["src/a.rs".to_string(), "b.txt".to_string()];
        assert_eq!(overlapping_files(&changed, &["src\\a.rs".to_string(), "c.txt".to_string()]), vec!["src/a.rs".to_string()]);
        assert!(overlapping_files(&changed, &[]).is_empty());
    }

    #[::core::prelude::v1::test]
    fn merges_a_branch_but_never_over_uncommitted_work() {
        let project = temp_repo("merge");
        let main_branch = git(&project, &["rev-parse", "--abbrev-ref", "HEAD"]).trim().to_string();
        git(&project, &["checkout", "-q", "-b", "side"]);
        std::fs::write(project.join("a.txt"), "one\nchanged\n").unwrap();
        std::fs::write(project.join("new.txt"), "fresh\n").unwrap();
        git(&project, &["add", "-A"]);
        git(&project, &["commit", "-q", "-m", "side work"]);
        git(&project, &["checkout", "-q", &main_branch]);

        std::fs::write(project.join("a.txt"), "my own edit\n").unwrap();
        let refused = merge_branch(&project, &main_branch, "side", "Merge side").unwrap_err();
        assert_eq!(refused, MergeError::UncommittedOverlap(vec!["a.txt".to_string()]));
        assert!(!project.join("new.txt").exists());

        git(&project, &["checkout", "--", "a.txt"]);
        merge_branch(&project, &main_branch, "side", "Merge side").unwrap();
        assert_eq!(std::fs::read_to_string(project.join("new.txt")).unwrap().trim(), "fresh");
        assert!(git(&project, &["log", "--merges", "--oneline"]).contains("Merge side"));
        let _ = std::fs::remove_dir_all(project);
    }
}
