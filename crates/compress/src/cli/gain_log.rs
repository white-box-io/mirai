//! One JSON line per `mirai-compress run`, in `~/.mirai/compress_log.jsonl`, so `gain` can add them up.

use std::io::Write;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct LogEntry {
    pub time: u64,
    pub command: String,
    pub filter: String,
    pub bytes_in: u64,
    pub bytes_out: u64,
}

pub fn log_path() -> Option<PathBuf> {
    let home = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME"))?;
    Some(PathBuf::from(home).join(".mirai").join("compress_log.jsonl"))
}

/// Never fails the run: a log that cannot be written is skipped.
pub fn append(command: &str, filter: &str, bytes_in: usize, bytes_out: usize) {
    let Some(path) = log_path() else { return };
    let entry = LogEntry {
        time: SystemTime::now().duration_since(UNIX_EPOCH).map(|elapsed| elapsed.as_secs()).unwrap_or(0),
        command: command_key(command),
        filter: filter.to_string(),
        bytes_in: bytes_in as u64,
        bytes_out: bytes_out as u64,
    };
    let Ok(line) = serde_json::to_string(&entry) else { return };
    if let Some(folder) = path.parent() {
        let _ = std::fs::create_dir_all(folder);
    }
    if let Ok(mut file) = std::fs::OpenOptions::new().create(true).append(true).open(&path) {
        let _ = writeln!(file, "{line}");
    }
}

pub fn read_all() -> Vec<LogEntry> {
    let Some(path) = log_path() else { return Vec::new() };
    let text = std::fs::read_to_string(path).unwrap_or_default();
    parse_lines(&text)
}

pub fn parse_lines(text: &str) -> Vec<LogEntry> {
    text.lines().filter_map(|line| serde_json::from_str(line).ok()).collect()
}

/// The program and its first argument (`git status`, `cargo test`), so the log never holds paths or secrets.
pub fn command_key(command: &str) -> String {
    command
        .split_whitespace()
        .take(2)
        .map(|word| word.rsplit(['/', '\\']).next().unwrap_or(word))
        .filter(|word| !word.starts_with('-'))
        .collect::<Vec<_>>()
        .join(" ")
}
