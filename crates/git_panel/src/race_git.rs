//! Git side of a "Race": the same task runs on several accounts, each in its own worktree under
//! `<project>/.mirai-worktrees/race-<id>-<n>` on its own branch `mirai/race-<id>-<n>`. Nothing here talks to a
//! remote. Every function is blocking: call it off the UI thread.

use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use crate::git_cli;

pub const RACE_FOLDER: &str = ".mirai-worktrees";
pub const ORPHAN_AGE: Duration = Duration::from_secs(7 * 24 * 60 * 60);
const EXCLUDE_LINE: &str = ".mirai-worktrees/";
const FALLBACK_IDENTITY: [&str; 4] = ["-c", "user.name=Mirai", "-c", "user.email=mirai@localhost"];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileStat {
    pub path: String,
    pub added: u32,
    pub removed: u32,
}

#[derive(Debug, PartialEq, Eq)]
pub enum ApplyError {
    /// Files the candidate changed that also have uncommitted changes in the main working tree.
    UncommittedOverlap(Vec<String>),
    Git(String),
}

impl ApplyError {
    pub fn text(&self) -> String {
        match self {
            ApplyError::UncommittedOverlap(files) => format!("Uncommitted changes in your project would be overwritten: {}. Commit or stash them first.", files.join(", ")),
            ApplyError::Git(message) => message.clone(),
        }
    }
}

// ---------- names and eligibility ----------

pub fn new_race_id() -> String {
    let nanos = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map(|elapsed| elapsed.as_nanos()).unwrap_or_default();
    format!("{:06x}", nanos & 0xff_ffff)
}

pub fn candidate_name(race_id: &str, number: usize) -> String {
    format!("race-{race_id}-{number}")
}

pub fn candidate_branch(race_id: &str, number: usize) -> String {
    format!("mirai/{}", candidate_name(race_id, number))
}

pub fn candidate_folder(project: &Path, race_id: &str, number: usize) -> PathBuf {
    project.join(RACE_FOLDER).join(candidate_name(race_id, number))
}

/// "race-ab12cd-2" -> "ab12cd".
pub fn race_id_of_folder_name(name: &str) -> Option<String> {
    let rest = name.strip_prefix("race-")?;
    let (id, number) = rest.rsplit_once('-')?;
    let valid = !id.is_empty() && !id.contains('-') && number.parse::<usize>().is_ok();
    valid.then(|| id.to_string())
}

/// Why a race cannot start here, or None. Races need a local git project that is not linked to a server.
pub fn race_blocker(has_git_folder: bool, linked_to_server: bool) -> Option<&'static str> {
    if linked_to_server {
        return Some("Races only run on local git projects, not server-linked ones");
    }
    if !has_git_folder {
        return Some("Races need a git project: this folder has no git repository");
    }
    None
}

pub fn has_git_folder(project: &Path) -> bool {
    project.join(".git").exists()
}

// ---------- setup ----------

/// The commit the race starts from. Fails when the repository has no commit yet.
pub fn head_commit(project: &Path) -> Result<String, String> {
    git_cli::run(project, ["rev-parse", "--verify", "HEAD"]).map(|text| text.trim().to_string()).map_err(|_| "the repository has no commit yet; commit once first".to_string())
}

/// `text` with the worktree folder added as an ignore line; None when it is already there.
pub fn with_exclude_line(text: &str) -> Option<String> {
    if text.lines().any(|line| line.trim() == EXCLUDE_LINE) {
        return None;
    }
    let separator = if text.is_empty() || text.ends_with('\n') { "" } else { "\n" };
    Some(format!("{text}{separator}{EXCLUDE_LINE}\n"))
}

/// Adds the worktree folder to `.git/info/exclude`, so it is never committed and never shows as untracked.
fn ensure_excluded(project: &Path) -> Result<(), String> {
    let relative = git_cli::run(project, ["rev-parse", "--git-path", "info/exclude"])?;
    let exclude_file = project.join(relative.trim());
    let current = std::fs::read_to_string(&exclude_file).unwrap_or_default();
    let Some(updated) = with_exclude_line(&current) else { return Ok(()) };
    if let Some(parent) = exclude_file.parent() {
        std::fs::create_dir_all(parent).map_err(|error| error.to_string())?;
    }
    std::fs::write(&exclude_file, updated).map_err(|error| error.to_string())
}

/// Makes the candidate's worktree and branch from the current HEAD.
pub fn add_candidate(project: &Path, race_id: &str, number: usize) -> Result<PathBuf, String> {
    ensure_excluded(project)?;
    let folder = candidate_folder(project, race_id, number);
    let branch = candidate_branch(race_id, number);
    let folder_text = folder.to_string_lossy().into_owned();
    git_cli::run(project, ["worktree", "add", folder_text.as_str(), "-b", branch.as_str(), "HEAD"])?;
    Ok(folder)
}

// ---------- results ----------

fn identity_args(folder: &Path) -> Vec<String> {
    let has_name = git_cli::run(folder, ["config", "user.name"]).is_ok_and(|name| !name.trim().is_empty());
    if has_name { Vec::new() } else { FALLBACK_IDENTITY.iter().map(|part| part.to_string()).collect() }
}

/// Commits everything the agent left in the worktree. False when there was nothing to commit.
pub fn commit_all(folder: &Path, message: &str) -> Result<bool, String> {
    if git_cli::run(folder, ["status", "--porcelain"])?.trim().is_empty() {
        return Ok(false);
    }
    git_cli::run(folder, ["add", "-A"])?;
    let mut args = identity_args(folder);
    args.extend(["commit", "--no-verify", "-m", message].map(String::from));
    git_cli::run(folder, args)?;
    Ok(true)
}

pub fn parse_numstat(output: &str) -> Vec<FileStat> {
    output
        .lines()
        .filter_map(|line| {
            let mut parts = line.splitn(3, '\t');
            let (added, removed, path) = (parts.next()?, parts.next()?, parts.next()?);
            Some(FileStat { path: path.to_string(), added: added.parse().unwrap_or(0), removed: removed.parse().unwrap_or(0) })
        })
        .collect()
}

/// What `branch` changed since `base`.
pub fn changed_files(project: &Path, base: &str, branch: &str) -> Result<Vec<FileStat>, String> {
    git_cli::run(project, ["diff", "--numstat", "--no-renames", base, branch]).map(|output| parse_numstat(&output))
}

/// The file's text at `revision`; empty when the file does not exist there.
pub fn file_at(project: &Path, revision: &str, path: &str) -> String {
    git_cli::run(project, ["show", format!("{revision}:{path}").as_str()]).unwrap_or_default()
}

/// Paths with uncommitted changes (from `status --porcelain -z`, renames off).
pub fn parse_porcelain_z(output: &str) -> Vec<String> {
    output.split('\0').filter(|record| record.len() > 3).map(|record| record[3..].to_string()).collect()
}

fn dirty_paths(project: &Path) -> Result<Vec<String>, String> {
    git_cli::run(project, ["-c", "status.renames=false", "status", "--porcelain", "-z", "--untracked-files=all"]).map(|output| parse_porcelain_z(&output))
}

/// Files in both lists, slashes compared as `/`.
pub fn overlapping_files(changed: &[String], dirty: &[String]) -> Vec<String> {
    let same = |left: &str, right: &str| left.replace('\\', "/") == right.replace('\\', "/");
    changed.iter().filter(|path| dirty.iter().any(|other| same(path, other))).cloned().collect()
}

/// Files the candidate changed that also have uncommitted changes in the main working tree.
pub fn conflicting_files(project: &Path, base: &str, branch: &str) -> Result<Vec<String>, String> {
    let changed: Vec<String> = changed_files(project, base, branch)?.into_iter().map(|stat| stat.path).collect();
    Ok(overlapping_files(&changed, &dirty_paths(project)?))
}

// ---------- apply and clean up ----------

/// Merges the candidate's branch into the current branch (`merge --no-ff`). Refuses when the main working tree has
/// uncommitted changes in the same files. Never pushes.
pub fn apply_candidate(project: &Path, base: &str, branch: &str, message: &str) -> Result<String, ApplyError> {
    let overlap = conflicting_files(project, base, branch).map_err(ApplyError::Git)?;
    if !overlap.is_empty() {
        return Err(ApplyError::UncommittedOverlap(overlap));
    }
    let mut args = identity_args(project);
    args.extend(["merge", "--no-ff", "-m", message, branch].map(String::from));
    match git_cli::run(project, args) {
        Ok(_) => Ok(format!("Merged {branch}")),
        Err(error) => {
            let _ = git_cli::run(project, ["merge", "--abort"]);
            Err(ApplyError::Git(format!("merge failed: {error}")))
        }
    }
}

/// Removes every worktree folder and branch of one race. Keeps going after a failure and returns what went wrong.
pub fn remove_race(project: &Path, race_id: &str) -> Result<(), String> {
    let mut problems: Vec<String> = Vec::new();
    let race_folder = project.join(RACE_FOLDER);
    for entry in std::fs::read_dir(&race_folder).into_iter().flatten().flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if race_id_of_folder_name(&name).as_deref() != Some(race_id) {
            continue;
        }
        let folder_text = entry.path().to_string_lossy().into_owned();
        if let Err(error) = git_cli::run(project, ["worktree", "remove", "--force", folder_text.as_str()]) {
            problems.push(error);
        }
        if entry.path().exists() {
            if let Err(error) = std::fs::remove_dir_all(entry.path()) {
                problems.push(format!("{folder_text}: {error}"));
            }
        }
    }
    let _ = git_cli::run(project, ["worktree", "prune"]);
    let pattern = format!("mirai/race-{race_id}-*");
    let branches = git_cli::run(project, ["branch", "--list", "--format=%(refname:short)", pattern.as_str()]).unwrap_or_default();
    for branch in branches.lines().map(str::trim).filter(|branch| !branch.is_empty()) {
        if let Err(error) = git_cli::run(project, ["branch", "-D", branch]) {
            problems.push(error);
        }
    }
    let _ = std::fs::remove_dir(&race_folder);
    if problems.is_empty() { Ok(()) } else { Err(problems.join("; ")) }
}

fn is_at_least_this_old(modified: SystemTime, now: SystemTime, age: Duration) -> bool {
    now.duration_since(modified).is_ok_and(|elapsed| elapsed >= age)
}

/// Removes races whose worktree folders are at least `age` old (app start: 7 days). Returns how many races went.
pub fn cleanup_orphans(project: &Path, age: Duration, keep_race_ids: &[String]) -> usize {
    let race_folder = project.join(RACE_FOLDER);
    let now = SystemTime::now();
    let mut old_races: Vec<String> = Vec::new();
    for entry in std::fs::read_dir(&race_folder).into_iter().flatten().flatten() {
        let Some(race_id) = race_id_of_folder_name(&entry.file_name().to_string_lossy()) else { continue };
        let modified = entry.metadata().and_then(|metadata| metadata.modified());
        let kept = keep_race_ids.contains(&race_id);
        if !kept && modified.is_ok_and(|modified| is_at_least_this_old(modified, now, age)) && !old_races.contains(&race_id) {
            old_races.push(race_id);
        }
    }
    for race_id in &old_races {
        let _ = remove_race(project, race_id);
    }
    if race_folder.exists() {
        let _ = git_cli::run(project, ["worktree", "prune"]);
    }
    old_races.len()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn git(folder: &Path, args: &[&str]) -> String {
        git_cli::run(folder, args.iter().copied()).unwrap_or_else(|error| panic!("git {args:?} failed: {error}"))
    }

    fn temp_repo(label: &str) -> PathBuf {
        let folder = std::env::temp_dir().join(format!("mirai-race-test-{label}-{}", new_race_id()));
        std::fs::create_dir_all(&folder).unwrap();
        git(&folder, &["init", "-q"]);
        git(&folder, &["config", "user.name", "Test"]);
        git(&folder, &["config", "user.email", "test@example.com"]);
        std::fs::write(folder.join("a.txt"), "one\n").unwrap();
        std::fs::write(folder.join("b.txt"), "two\n").unwrap();
        git(&folder, &["add", "-A"]);
        git(&folder, &["commit", "-q", "-m", "first"]);
        folder
    }

    #[test]
    fn names_and_folders_follow_the_race_id() {
        assert_eq!(candidate_name("ab12cd", 2), "race-ab12cd-2");
        assert_eq!(candidate_branch("ab12cd", 2), "mirai/race-ab12cd-2");
        let folder = candidate_folder(Path::new("proj"), "ab12cd", 1);
        assert!(folder.ends_with(Path::new(".mirai-worktrees").join("race-ab12cd-1")));
        assert_eq!(race_id_of_folder_name("race-ab12cd-3").as_deref(), Some("ab12cd"));
        assert_eq!(race_id_of_folder_name("race-ab12cd"), None);
        assert_eq!(race_id_of_folder_name("other-ab12cd-3"), None);
        assert_eq!(race_id_of_folder_name("race-x-y-3"), None);
        assert_eq!(new_race_id().len(), 6);
    }

    #[test]
    fn only_local_git_projects_can_race() {
        assert_eq!(race_blocker(true, false), None);
        assert!(race_blocker(true, true).unwrap().contains("server-linked"));
        assert!(race_blocker(false, false).unwrap().contains("no git repository"));
        let plain = std::env::temp_dir().join(format!("mirai-race-plain-{}", new_race_id()));
        std::fs::create_dir_all(&plain).unwrap();
        assert!(!has_git_folder(&plain));
        let repo = temp_repo("eligible");
        assert!(has_git_folder(&repo));
        assert!(head_commit(&repo).is_ok());
        let _ = std::fs::remove_dir_all(plain);
        let _ = std::fs::remove_dir_all(repo);
    }

    #[test]
    fn parsers_read_git_output() {
        assert_eq!(with_exclude_line("target/"), Some("target/\n.mirai-worktrees/\n".to_string()));
        assert_eq!(with_exclude_line(""), Some(".mirai-worktrees/\n".to_string()));
        assert_eq!(with_exclude_line("x\n.mirai-worktrees/\n"), None);
        let stats = parse_numstat("3\t1\tsrc/a.rs\n-\t-\timg.png\n");
        assert_eq!(stats, vec![FileStat { path: "src/a.rs".into(), added: 3, removed: 1 }, FileStat { path: "img.png".into(), added: 0, removed: 0 }]);
        assert_eq!(parse_porcelain_z(" M a.txt\0?? new dir/b.txt\0"), vec!["a.txt".to_string(), "new dir/b.txt".to_string()]);
        let changed = vec!["src/a.rs".to_string(), "b.txt".to_string()];
        assert_eq!(overlapping_files(&changed, &["src\\a.rs".to_string(), "c.txt".to_string()]), vec!["src/a.rs".to_string()]);
        assert!(overlapping_files(&changed, &[]).is_empty());
    }

    #[test]
    fn race_candidate_is_applied_then_everything_is_removed() {
        let project = temp_repo("apply");
        let base = head_commit(&project).unwrap();
        let folder = add_candidate(&project, "aaaaaa", 1).unwrap();
        assert!(folder.is_dir());
        assert!(std::fs::read_to_string(project.join(".git/info/exclude")).unwrap().contains(".mirai-worktrees/"));
        assert!(git(&project, &["status", "--porcelain"]).trim().is_empty(), "worktree folder must stay out of status");
        assert!(!commit_all(&folder, "nothing").unwrap());

        std::fs::write(folder.join("a.txt"), "one\nchanged\n").unwrap();
        std::fs::write(folder.join("new.txt"), "fresh\n").unwrap();
        assert!(commit_all(&folder, "Mirai race candidate").unwrap());
        let stats = changed_files(&project, &base, &candidate_branch("aaaaaa", 1)).unwrap();
        assert_eq!(stats.len(), 2);
        assert_eq!(file_at(&project, &candidate_branch("aaaaaa", 1), "new.txt").trim(), "fresh");
        assert_eq!(file_at(&project, &base, "new.txt"), "");

        std::fs::write(project.join("a.txt"), "my own edit\n").unwrap();
        let refused = apply_candidate(&project, &base, &candidate_branch("aaaaaa", 1), "Mirai race").unwrap_err();
        assert_eq!(refused, ApplyError::UncommittedOverlap(vec!["a.txt".to_string()]));
        assert!(refused.text().contains("a.txt"));
        assert!(!project.join("new.txt").exists());

        git(&project, &["checkout", "--", "a.txt"]);
        apply_candidate(&project, &base, &candidate_branch("aaaaaa", 1), "Mirai race").unwrap();
        assert_eq!(std::fs::read_to_string(project.join("new.txt")).unwrap().trim(), "fresh");
        assert!(git(&project, &["log", "--merges", "--oneline"]).contains("Mirai race"));

        remove_race(&project, "aaaaaa").unwrap();
        assert!(!folder.exists());
        assert!(git(&project, &["branch", "--list", "mirai/race-aaaaaa-*"]).trim().is_empty());
        assert!(!project.join(RACE_FOLDER).exists());
        let _ = std::fs::remove_dir_all(project);
    }

    #[test]
    fn old_orphan_races_are_cleaned_and_young_ones_stay() {
        let project = temp_repo("orphans");
        let old_folder = add_candidate(&project, "bbbbbb", 1).unwrap();
        assert_eq!(cleanup_orphans(&project, ORPHAN_AGE, &[]), 0);
        assert!(old_folder.is_dir());
        assert_eq!(cleanup_orphans(&project, Duration::ZERO, &["bbbbbb".to_string()]), 0);
        assert!(old_folder.is_dir(), "a saved open race is never cleaned");
        assert_eq!(cleanup_orphans(&project, Duration::ZERO, &[]), 1);
        assert!(!old_folder.exists());
        assert!(git(&project, &["branch", "--list", "mirai/race-bbbbbb-*"]).trim().is_empty());
        assert!(is_at_least_this_old(SystemTime::UNIX_EPOCH, SystemTime::now(), ORPHAN_AGE));
        assert!(!is_at_least_this_old(SystemTime::now(), SystemTime::now(), ORPHAN_AGE));
        let _ = std::fs::remove_dir_all(project);
    }
}
