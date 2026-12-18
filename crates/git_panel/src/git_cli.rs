//! Runs `git -C <folder> ...` and parses its output. The parsers are plain functions over text.

use std::collections::HashMap;
use std::ffi::{OsStr, OsString};
use std::path::Path;
use std::process::{Command, Stdio};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChangeKind {
    Added,
    Modified,
    Deleted,
    Renamed,
    TypeChanged,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChangedFile {
    pub path: String,
    pub original_path: Option<String>,
    pub staged: Option<ChangeKind>,
    pub unstaged: Option<ChangeKind>,
    pub untracked: bool,
    pub conflicted: bool,
}

impl ChangedFile {
    pub fn is_staged(&self) -> bool {
        self.staged.is_some() && !self.conflicted
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BranchStatus {
    pub name: String,
    pub upstream: Option<String>,
    pub ahead: u32,
    pub behind: u32,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StatusReport {
    pub branch: BranchStatus,
    pub files: Vec<ChangedFile>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Commit {
    pub hash: String,
    pub short_hash: String,
    pub author: String,
    pub age: String,
    pub summary: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Branch {
    pub name: String,
    pub current: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LineCounts {
    pub added: u32,
    pub removed: u32,
}

pub type CountsByPath = HashMap<String, LineCounts>;

pub fn command(folder: &Path) -> Command {
    let mut command = match wsl_for(folder) {
        Some(wsl) => {
            let linux_cwd = wsl.linux_str();
            remote_wsl::WslCommand::new(wsl.distro, linux_cwd, "git", Vec::<String>::new()).into_command()
        }
        None => {
            let mut command = Command::new("git");
            command.arg("-C").arg(folder);
            command
        }
    };
    command.env("GIT_TERMINAL_PROMPT", "0").stdin(Stdio::null());
    hide_window(&mut command);
    command
}

/// Plain `git` for work outside any repo, like merging temp files.
pub(crate) fn local_command() -> Command {
    let mut command = Command::new("git");
    command.env("GIT_TERMINAL_PROMPT", "0").stdin(Stdio::null());
    hide_window(&mut command);
    command
}

fn hide_window(command: &mut Command) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt as _;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    #[cfg(not(windows))]
    let _ = command;
}

fn wsl_for(folder: &Path) -> Option<remote_wsl::WslPath> {
    remote_wsl::WslPath::parse(&folder.to_string_lossy())
}

/// Maps Linux paths in git's output back to `\\wsl.localhost\<distro>\...` for a WSL repo.
pub(crate) fn map_output(folder: &Path, text: String) -> String {
    match wsl_for(folder) {
        Some(wsl) => remote_wsl::linux_paths_to_windows(&text, &wsl.distro, remote_wsl::WslPathStyle::Localhost),
        None => text,
    }
}

fn map_argument(arg: OsString, wsl: Option<&remote_wsl::WslPath>) -> OsString {
    let Some(wsl) = wsl else { return arg };
    let Some(text) = arg.to_str() else { return arg };
    let mapped = remote_wsl::windows_paths_to_linux(text, &wsl.distro);
    if mapped == text { arg } else { OsString::from(mapped) }
}

/// Standard output on success; the error text (stderr, else stdout) on failure.
pub fn run<I, S>(folder: &Path, args: I) -> Result<String, String>
where
    I: IntoIterator<Item = S>,
    S: AsRef<OsStr>,
{
    let wsl = wsl_for(folder);
    let args: Vec<OsString> = args.into_iter().map(|arg| map_argument(arg.as_ref().to_os_string(), wsl.as_ref())).collect();
    let limit = crate::git_timeout::limit_for(&args);
    let mut git = command(folder);
    git.args(&args);
    let output = crate::git_timeout::output_within(git, limit)?;
    let stdout = map_output(folder, String::from_utf8_lossy(&output.stdout).into_owned());
    if output.status.success() {
        return Ok(stdout);
    }
    let stderr = map_output(folder, String::from_utf8_lossy(&output.stderr).trim().to_string());
    Err(if stderr.is_empty() { stdout.trim().to_string() } else { stderr })
}

pub fn parse_status(output: &str) -> StatusReport {
    let mut report = StatusReport::default();
    let mut records = output.split('\0').filter(|record| !record.is_empty());
    while let Some(record) = records.next() {
        if let Some(header) = record.strip_prefix("# ") {
            apply_header(&mut report.branch, header);
        } else if let Some(path) = record.strip_prefix("? ") {
            report.files.push(untracked_file(path));
        } else if record.starts_with("1 ") {
            report.files.extend(parse_ordinary(record));
        } else if record.starts_with("2 ") {
            let original = records.next().map(String::from);
            report.files.extend(parse_renamed(record, original));
        } else if record.starts_with("u ") {
            report.files.extend(parse_conflict(record));
        }
    }
    report
}

fn apply_header(branch: &mut BranchStatus, header: &str) {
    if let Some(name) = header.strip_prefix("branch.head ") {
        branch.name = name.to_string();
    } else if let Some(upstream) = header.strip_prefix("branch.upstream ") {
        branch.upstream = Some(upstream.to_string());
    } else if let Some(counts) = header.strip_prefix("branch.ab ") {
        let mut numbers = counts.split(' ').filter_map(|part| part.trim_start_matches(['+', '-']).parse::<u32>().ok());
        branch.ahead = numbers.next().unwrap_or(0);
        branch.behind = numbers.next().unwrap_or(0);
    }
}

fn change_kind(code: char) -> Option<ChangeKind> {
    match code {
        'A' | 'C' => Some(ChangeKind::Added),
        'M' => Some(ChangeKind::Modified),
        'D' => Some(ChangeKind::Deleted),
        'R' => Some(ChangeKind::Renamed),
        'T' => Some(ChangeKind::TypeChanged),
        _ => None,
    }
}

fn kinds_of(codes: &str) -> (Option<ChangeKind>, Option<ChangeKind>) {
    let mut letters = codes.chars();
    let staged = letters.next().and_then(change_kind);
    let unstaged = letters.next().and_then(change_kind);
    (staged, unstaged)
}

fn untracked_file(path: &str) -> ChangedFile {
    ChangedFile { path: path.to_string(), original_path: None, staged: None, unstaged: None, untracked: true, conflicted: false }
}

fn parse_ordinary(record: &str) -> Option<ChangedFile> {
    let mut parts = record.splitn(9, ' ');
    let codes = parts.nth(1)?;
    let path = parts.nth(6)?;
    let (staged, unstaged) = kinds_of(codes);
    Some(ChangedFile { path: path.to_string(), original_path: None, staged, unstaged, untracked: false, conflicted: false })
}

fn parse_renamed(record: &str, original: Option<String>) -> Option<ChangedFile> {
    let mut parts = record.splitn(10, ' ');
    let codes = parts.nth(1)?;
    let path = parts.nth(7)?;
    let (staged, unstaged) = kinds_of(codes);
    Some(ChangedFile { path: path.to_string(), original_path: original, staged, unstaged, untracked: false, conflicted: false })
}

fn parse_conflict(record: &str) -> Option<ChangedFile> {
    let path = record.splitn(11, ' ').nth(10)?;
    Some(ChangedFile { path: path.to_string(), original_path: None, staged: None, unstaged: Some(ChangeKind::Modified), untracked: false, conflicted: true })
}

pub fn parse_log(output: &str) -> Vec<Commit> {
    output
        .lines()
        .filter_map(|line| {
            let mut fields = line.split('\x1f');
            Some(Commit {
                hash: fields.next()?.to_string(),
                short_hash: fields.next()?.to_string(),
                author: fields.next()?.to_string(),
                age: fields.next()?.to_string(),
                summary: fields.next()?.to_string(),
            })
        })
        .collect()
}

pub fn parse_branches(output: &str) -> Vec<Branch> {
    output
        .lines()
        .filter_map(|line| {
            let (name, marker) = line.split_once('\x1f')?;
            Some(Branch { name: name.to_string(), current: marker.trim() == "*" })
        })
        .collect()
}

/// `git diff --numstat -z --no-renames` text: `added TAB removed TAB path` records. Binary files count as 0.
pub fn parse_numstat(output: &str) -> Vec<(String, LineCounts)> {
    output
        .split('\0')
        .filter_map(|record| {
            let mut fields = record.trim_start_matches('\n').splitn(3, '\t');
            let added = fields.next()?.parse().unwrap_or(0);
            let removed = fields.next()?.parse().unwrap_or(0);
            let path = fields.next()?.to_string();
            Some((path, LineCounts { added, removed }))
        })
        .collect()
}

pub fn add_counts(totals: &mut CountsByPath, counts: Vec<(String, LineCounts)>) {
    for (path, count) in counts {
        let total = totals.entry(path).or_default();
        total.added += count.added;
        total.removed += count.removed;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn status_reads_branch_and_counts() {
        let output = "# branch.oid abc\0# branch.head main\0# branch.upstream origin/main\0# branch.ab +2 -3\0";
        let report = parse_status(output);
        assert_eq!(report.branch, BranchStatus { name: "main".into(), upstream: Some("origin/main".into()), ahead: 2, behind: 3 });
        assert!(report.files.is_empty());
    }

    #[::core::prelude::v1::test]
    fn status_reads_staged_unstaged_and_untracked() {
        let output = "1 M. N... 100644 100644 100644 aaa bbb src/staged.rs\01 .M N... 100644 100644 100644 aaa bbb src/dirty.rs\01 AM N... 000000 100644 100644 000 bbb both.rs\0? new file.txt\0";
        let files = parse_status(output).files;
        assert_eq!(files.len(), 4);
        assert_eq!((files[0].staged, files[0].unstaged), (Some(ChangeKind::Modified), None));
        assert!(files[0].is_staged());
        assert_eq!((files[1].staged, files[1].unstaged), (None, Some(ChangeKind::Modified)));
        assert_eq!((files[2].staged, files[2].unstaged), (Some(ChangeKind::Added), Some(ChangeKind::Modified)));
        assert!(files[3].untracked);
        assert_eq!(files[3].path, "new file.txt");
    }

    #[::core::prelude::v1::test]
    fn status_reads_rename_with_original_path() {
        let output = "2 R. N... 100644 100644 100644 aaa bbb R100 new name.rs\0old name.rs\0? other.txt\0";
        let files = parse_status(output).files;
        assert_eq!(files.len(), 2);
        assert_eq!(files[0].path, "new name.rs");
        assert_eq!(files[0].original_path.as_deref(), Some("old name.rs"));
        assert_eq!(files[0].staged, Some(ChangeKind::Renamed));
        assert_eq!(files[1].path, "other.txt");
    }

    #[::core::prelude::v1::test]
    fn status_reads_conflicts() {
        let output = "u UU N... 100644 100644 100644 100644 aaa bbb ccc conflicted.rs\0";
        let files = parse_status(output).files;
        assert_eq!(files.len(), 1);
        assert!(files[0].conflicted);
        assert!(!files[0].is_staged());
        assert_eq!(files[0].path, "conflicted.rs");
    }

    #[::core::prelude::v1::test]
    fn log_splits_fields() {
        let output = "aaaa1111\x1faaaa111\x1fAda\x1f2 hours ago\x1fFix the thing\nbbbb2222\x1fbbbb222\x1fLin\x1f3 days ago\x1fAdd: more";
        let commits = parse_log(output);
        assert_eq!(commits.len(), 2);
        assert_eq!(commits[0].summary, "Fix the thing");
        assert_eq!(commits[1].author, "Lin");
        assert_eq!(commits[1].short_hash, "bbbb222");
    }

    #[::core::prelude::v1::test]
    fn log_parses_two_thousand_commits_quickly() {
        let output: String = (0..2000).map(|index| format!("hash{index}\x1fh{index}\x1fAda\x1f1 day ago\x1fSummary {index}\n")).collect();
        let started = std::time::Instant::now();
        let commits = parse_log(&output);
        assert_eq!(commits.len(), 2000);
        assert_eq!(commits[1999].summary, "Summary 1999");
        assert!(started.elapsed() < std::time::Duration::from_millis(200));
    }

    #[::core::prelude::v1::test]
    fn branches_mark_the_current_one() {
        let branches = parse_branches("main\x1f*\nfeature/x\x1f \n");
        assert_eq!(branches, vec![Branch { name: "main".into(), current: true }, Branch { name: "feature/x".into(), current: false }]);
    }

    #[::core::prelude::v1::test]
    fn numstat_reads_counts_and_binary() {
        let counts = parse_numstat("3\t1\tsrc/a.rs\0-\t-\timage.png\0");
        assert_eq!(counts[0], ("src/a.rs".to_string(), LineCounts { added: 3, removed: 1 }));
        assert_eq!(counts[1], ("image.png".to_string(), LineCounts { added: 0, removed: 0 }));
    }

    #[::core::prelude::v1::test]
    fn counts_add_up_across_staged_and_unstaged() {
        let mut totals = CountsByPath::new();
        add_counts(&mut totals, vec![("a.rs".into(), LineCounts { added: 2, removed: 1 })]);
        add_counts(&mut totals, vec![("a.rs".into(), LineCounts { added: 1, removed: 0 })]);
        assert_eq!(totals["a.rs"], LineCounts { added: 3, removed: 1 });
    }
}
