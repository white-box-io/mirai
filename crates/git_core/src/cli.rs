//! Runs `git -C <folder> ...` and parses its output.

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
pub struct Branch {
    pub name: String,
    pub current: bool,
}

pub fn command(folder: &Path) -> Command {
    let mut command = Command::new("git");
    command.arg("-C").arg(folder).env("GIT_TERMINAL_PROMPT", "0").stdin(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt as _;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    command
}

/// Standard output on success; the error text (stderr, else stdout) on failure.
pub fn run<I, S>(folder: &Path, args: I) -> Result<String, String>
where
    I: IntoIterator<Item = S>,
    S: AsRef<OsStr>,
{
    let args: Vec<OsString> = args.into_iter().map(|arg| arg.as_ref().to_os_string()).collect();
    let limit = crate::timeout::limit_for(&args);
    let mut git = command(folder);
    git.args(&args);
    let output = crate::timeout::output_within(git, limit)?;
    let stdout = String::from_utf8_lossy(&output.stdout).into_owned();
    if output.status.success() {
        return Ok(stdout);
    }
    let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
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

pub fn parse_branches(output: &str) -> Vec<Branch> {
    output
        .lines()
        .filter_map(|line| {
            let (name, marker) = line.split_once('\x1f')?;
            Some(Branch { name: name.to_string(), current: marker.trim() == "*" })
        })
        .collect()
}
