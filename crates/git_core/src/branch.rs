//! Git operations for reviewing changes across a branch.

use std::fs;
use std::path::Path;

use crate::cli::run;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BranchFile {
    pub path: String,
    pub old_path: Option<String>,
    pub status: char,
    pub added: u32,
    pub removed: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BranchCommit {
    pub hash: String,
    pub short_hash: String,
    pub subject: String,
    pub author: String,
    pub unix_time: i64,
}

pub fn merge_base(top: &Path, a: &str, b: &str) -> Result<String, String> {
    Ok(run(top, ["merge-base", a, b])?.trim().to_string())
}

/// The git config key that keeps the branch a worktree's branch was made from.
fn base_key(branch: &str) -> String {
    format!("branch.{branch}.miraibase")
}

/// Remembers that `branch` was made from `base`. Kept in the repo's shared config, so every worktree sees it.
pub fn record_base(top: &Path, branch: &str, base: &str) -> Result<(), String> {
    let (branch, base) = (branch.trim(), base.trim());
    if branch.is_empty() || base.is_empty() || base == "HEAD" {
        return Ok(());
    }
    run(top, ["config", base_key(branch).as_str(), base]).map(|_| ())
}

/// The branch the checked-out branch was made from, when Mirai made it and that branch still exists.
pub fn recorded_base(top: &Path) -> Option<String> {
    let branch = run(top, ["rev-parse", "--abbrev-ref", "HEAD"]).ok()?;
    let branch = branch.trim();
    if branch.is_empty() || branch == "HEAD" {
        return None;
    }
    let base = run(top, ["config", "--get", base_key(branch).as_str()]).ok()?;
    let base = base.trim().to_string();
    (!base.is_empty() && run(top, ["rev-parse", "--verify", "--quiet", base.as_str()]).is_ok()).then_some(base)
}

/// The current branch's name, or None when HEAD is detached.
pub fn current_branch(top: &Path) -> Option<String> {
    let branch = run(top, ["rev-parse", "--abbrev-ref", "HEAD"]).ok()?;
    let branch = branch.trim().to_string();
    (!branch.is_empty() && branch != "HEAD").then_some(branch)
}

pub fn default_base(top: &Path) -> String {
    if let Some(base) = recorded_base(top) {
        return base;
    }
    if let Ok(target) = run(top, ["symbolic-ref", "--quiet", "--short", "refs/remotes/origin/HEAD"]) {
        let target = target.trim();
        if !target.is_empty() { return target.to_string(); }
    }
    for candidate in ["main", "master"] {
        if run(top, ["rev-parse", "--verify", "--quiet", candidate]).is_ok() { return candidate.to_string(); }
    }
    "HEAD~1".to_string()
}

fn base_commit(top: &Path, base: &str) -> Result<String, String> { merge_base(top, base, "HEAD") }

pub fn branch_files(top: &Path, base: &str) -> Result<Vec<BranchFile>, String> {
    let base = base_commit(top, base)?;
    let changes = run(top, ["diff", "--name-status", "-z", "-M", &base, "--"])?;
    let counts = run(top, ["diff", "--numstat", "-z", "-M", &base, "--"])?;
    let mut numbers = std::collections::HashMap::new();
    let mut fields = counts.split('\0');
    while let Some(row) = fields.next() {
        if row.is_empty() { continue; }
        let mut parts = row.split('\t');
        let added = parts.next().unwrap_or("0").parse().unwrap_or(0);
        let removed = parts.next().unwrap_or("0").parse().unwrap_or(0);
        let path = parts.next().unwrap_or("");
        // A rename leaves the path empty and gives the old and the new path as the next two fields.
        let path = if path.is_empty() {
            let _old = fields.next();
            fields.next().unwrap_or("")
        } else {
            path
        };
        numbers.insert(path.to_string(), (added, removed));
    }
    let mut files = Vec::new();
    let mut fields = changes.split('\0');
    while let Some(status) = fields.next() {
        if status.is_empty() { continue; }
        let letter = status.chars().next().unwrap_or('M');
        let first = fields.next().unwrap_or("").to_string();
        let (old_path, path) = if letter == 'R' || letter == 'C' { (Some(first), fields.next().unwrap_or("").to_string()) } else { (None, first) };
        let (added, removed) = numbers.get(&path).copied().unwrap_or((0, 0));
        files.push(BranchFile { path, old_path, status: if letter == 'C' { 'A' } else { letter }, added, removed });
    }
    let untracked = run(top, ["ls-files", "--others", "--exclude-standard", "-z"])?;
    for path in untracked.split('\0').filter(|path| !path.is_empty()) {
        let added = fs::read(top.join(path)).map(|bytes| String::from_utf8_lossy(&bytes).lines().count() as u32).unwrap_or(0);
        files.push(BranchFile { path: path.to_string(), old_path: None, status: 'A', added, removed: 0 });
    }
    Ok(files)
}

pub fn branch_file_texts(top: &Path, base: &str, path: &str) -> Result<(String, String), String> {
    let base = base_commit(top, base)?;
    let old = run(top, ["show", &format!("{base}:{path}")]).unwrap_or_default();
    let current = match fs::read_to_string(top.join(path)) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(error) => return Err(error.to_string()),
    };
    Ok((old, current))
}

fn parse_commits(output: &str) -> Vec<BranchCommit> {
    output.lines().filter_map(|line| {
        let mut fields = line.splitn(5, '\x1f');
        Some(BranchCommit {
            hash: fields.next()?.to_string(), short_hash: fields.next()?.to_string(),
            subject: fields.next()?.to_string(), author: fields.next()?.to_string(),
            unix_time: fields.next()?.parse().ok()?,
        })
    }).collect()
}

pub fn branch_commits(top: &Path, base: &str) -> Result<Vec<BranchCommit>, String> {
    let base = base_commit(top, base)?;
    let format = "--format=%H%x1f%h%x1f%s%x1f%an%x1f%at";
    Ok(parse_commits(&run(top, ["log", format, &format!("{base}..HEAD")])?))
}

pub fn file_history(top: &Path, path: &str, limit: usize) -> Result<Vec<BranchCommit>, String> {
    let format = "--format=%H%x1f%h%x1f%s%x1f%an%x1f%at";
    Ok(parse_commits(&run(top, ["log", "--follow", &format!("-{limit}"), format, "--", path])?))
}

pub fn file_at(top: &Path, commit: &str, path: &str) -> Result<String, String> {
    run(top, ["show", &format!("{commit}:{}", path.replace('\\', "/"))])
}

pub fn cherry_pick(top: &Path, commit: &str) -> Result<(), String> {
    run(top, ["cherry-pick", commit]).map(|_| ()).map_err(|error| {
        if run(top, ["rev-parse", "--verify", "-q", "CHERRY_PICK_HEAD"]).is_ok() { format!("conflict: {error}") } else { error }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::Command;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn git(path: &Path, args: &[&str]) -> bool {
        Command::new("git").arg("-C").arg(path).args(args).output().is_ok_and(|output| output.status.success())
    }

    fn write(path: &Path, name: &str, text: &str) { fs::write(path.join(name), text).unwrap(); }

    #[test]
    fn reviews_branch_and_handles_conflict() {
        let root = std::env::temp_dir().join(format!("git-core-branch-{}", SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos()));
        fs::create_dir_all(&root).unwrap();
        if !git(&root, &["init", "-b", "main"]) { return; }
        for (key, value) in [("user.name", "Tester"), ("user.email", "tester@example.com"), ("core.autocrlf", "false")] {
            assert!(git(&root, &["config", key, value]));
        }
        write(&root, "same.txt", "base\n");
        assert!(git(&root, &["add", "."]) && git(&root, &["commit", "-m", "first"]));
        write(&root, "second.txt", "second\n");
        assert!(git(&root, &["add", "."]) && git(&root, &["commit", "-m", "second"]));
        assert!(git(&root, &["switch", "-c", "feature"]));
        write(&root, "same.txt", "feature\n");
        assert!(git(&root, &["commit", "-am", "feature change"]));
        write(&root, "same.txt", "working\n");
        write(&root, "new.txt", "new\nfile\n");
        assert!(git(&root, &["mv", "second.txt", "renamed.txt"]));
        let files = branch_files(&root, "main").unwrap();
        assert_eq!(files.len(), 3);
        let renamed = files.iter().find(|file| file.path == "renamed.txt").unwrap();
        assert_eq!((renamed.status, renamed.old_path.as_deref()), ('R', Some("second.txt")));
        assert_eq!(files.iter().find(|file| file.path == "same.txt").unwrap().status, 'M');
        assert_eq!(files.iter().find(|file| file.path == "new.txt").unwrap().added, 2);
        assert_eq!(branch_file_texts(&root, "main", "same.txt").unwrap(), ("base\n".to_string(), "working\n".to_string()));
        assert_eq!(default_base(&root), "main");
        assert_eq!(current_branch(&root).as_deref(), Some("feature"));
        assert!(git(&root, &["branch", "develop", "main"]));
        record_base(&root, "feature", "develop").unwrap();
        assert_eq!(recorded_base(&root).as_deref(), Some("develop"));
        assert_eq!(default_base(&root), "develop");
        assert!(git(&root, &["branch", "-D", "develop"]));
        assert_eq!(default_base(&root), "main", "a deleted base falls back");
        assert_eq!(merge_base(&root, "main", "HEAD").unwrap(), run(&root, ["rev-parse", "main"]).unwrap().trim());
        assert_eq!(branch_commits(&root, "main").unwrap().len(), 1);
        assert_eq!(file_history(&root, "same.txt", 10).unwrap().len(), 2);
        assert_eq!(file_at(&root, "HEAD", "same.txt").unwrap(), "feature\n");
        let conflict = root.with_file_name(format!("{}-conflict", root.file_name().unwrap().to_string_lossy()));
        fs::create_dir_all(&conflict).unwrap();
        assert!(git(&conflict, &["init", "-b", "main"]));
        for (key, value) in [("user.name", "Tester"), ("user.email", "tester@example.com")] { assert!(git(&conflict, &["config", key, value])); }
        write(&conflict, "same.txt", "base\n");
        assert!(git(&conflict, &["add", "."]) && git(&conflict, &["commit", "-m", "base"]));
        assert!(git(&conflict, &["switch", "-c", "source"]));
        write(&conflict, "same.txt", "source\n");
        assert!(git(&conflict, &["commit", "-am", "source"]));
        let commit = run(&conflict, ["rev-parse", "HEAD"]).unwrap();
        assert!(git(&conflict, &["switch", "main"]));
        write(&conflict, "same.txt", "target\n");
        assert!(git(&conflict, &["commit", "-am", "target"]));
        assert!(cherry_pick(&conflict, commit.trim()).unwrap_err().starts_with("conflict:"));
        let _ = fs::remove_dir_all(root);
        let _ = fs::remove_dir_all(conflict);
    }
}
