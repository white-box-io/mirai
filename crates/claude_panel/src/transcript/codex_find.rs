use std::fs::File;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};

use chrono::{DateTime, Days, Local, NaiveDate};

const START_SLACK_MS: u64 = 5000;
const RECENT_DAYS: u64 = 7;

/// (session id, cwd, start timestamp) from a rollout's first line.
fn session_meta(line: &str) -> Option<(String, String, String)> {
    let value: serde_json::Value = serde_json::from_str(line).ok()?;
    if value["type"] != "session_meta" {
        return None;
    }
    let payload = &value["payload"];
    let timestamp = payload["timestamp"].as_str().or(value["timestamp"].as_str())?;
    Some((payload["id"].as_str()?.to_string(), payload["cwd"].as_str()?.to_string(), timestamp.to_string()))
}

fn codex_sessions_dir() -> PathBuf {
    match std::env::var("CODEX_HOME") {
        Ok(folder) => PathBuf::from(folder).join("sessions"),
        Err(_) => paths::home_dir().join(".codex").join("sessions"),
    }
}

fn day_folder(date: NaiveDate) -> PathBuf {
    codex_sessions_dir().join(date.format("%Y/%m/%d").to_string())
}

fn recent_day_folders(day_count: u64) -> Vec<PathBuf> {
    let today = Local::now().date_naive();
    (0..day_count)
        .filter_map(|days_back| today.checked_sub_days(Days::new(days_back)))
        .map(day_folder)
        .collect()
}

fn rollout_files(folder: &Path) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(folder) else { return Vec::new() };
    entries
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|extension| extension == "jsonl"))
        .collect()
}

fn modified_ms(path: &Path) -> Option<u64> {
    let modified = std::fs::metadata(path).ok()?.modified().ok()?;
    let since_epoch = modified.duration_since(std::time::UNIX_EPOCH).ok()?;
    Some(since_epoch.as_millis() as u64)
}

fn first_line(path: &Path) -> Option<String> {
    let mut line = String::new();
    BufReader::new(File::open(path).ok()?).read_line(&mut line).ok()?;
    Some(line)
}

fn normalise_path(path: &str) -> String {
    path.replace('\\', "/").trim_end_matches('/').to_lowercase()
}

fn timestamp_ms(timestamp: &str) -> Option<u64> {
    let parsed = DateTime::parse_from_rfc3339(timestamp).ok()?;
    u64::try_from(parsed.timestamp_millis()).ok()
}

/// The rollout a Codex terminal just started: same folder, earliest start after `started_after_ms`.
pub fn find_rollout(cwd: &str, started_after_ms: u64) -> Option<(String, PathBuf)> {
    let earliest_start = started_after_ms.saturating_sub(START_SLACK_MS);
    let wanted_cwd = normalise_path(cwd);
    let mut candidates = Vec::new();
    for folder in recent_day_folders(2) {
        for path in rollout_files(&folder) {
            if modified_ms(&path).is_none_or(|modified| modified < earliest_start) {
                continue;
            }
            let Some((id, rollout_cwd, timestamp)) = first_line(&path).and_then(|line| session_meta(&line)) else {
                continue;
            };
            let Some(started) = timestamp_ms(&timestamp) else { continue };
            if started >= earliest_start && normalise_path(&rollout_cwd) == wanted_cwd {
                candidates.push((started, id, path));
            }
        }
    }
    candidates.into_iter().min_by_key(|(started, _, _)| *started).map(|(_, id, path)| (id, path))
}

/// The rollout file of a known Codex session id, looking back a week.
pub fn rollout_for_session(session_id: &str) -> Option<PathBuf> {
    recent_day_folders(RECENT_DAYS).into_iter().find_map(|folder| {
        let mut matches: Vec<PathBuf> = rollout_files(&folder)
            .into_iter()
            .filter(|path| path.file_name().is_some_and(|name| name.to_string_lossy().contains(session_id)))
            .collect();
        matches.sort_by_key(|path| std::cmp::Reverse(modified_ms(path)));
        matches.into_iter().next()
    })
}

/// `~/.claude/projects/<any folder>/<session id>.jsonl`.
pub fn claude_log_for_session(session_id: &str) -> Option<PathBuf> {
    let projects = paths::home_dir().join(".claude").join("projects");
    let file_name = format!("{session_id}.jsonl");
    std::fs::read_dir(projects)
        .ok()?
        .filter_map(Result::ok)
        .map(|entry| entry.path().join(&file_name))
        .find(|candidate| candidate.is_file())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths_match_across_slashes_case_and_trailing_slash() {
        assert_eq!(normalise_path("F:\\Live\\Mirai\\"), normalise_path("f:/live/mirai"));
        assert_ne!(normalise_path("F:/a"), normalise_path("F:/b"));
    }

    #[test]
    fn parses_rollout_timestamp() {
        assert_eq!(timestamp_ms("2026-12-05T05:55:08.382Z"), Some(1796450108382));
        assert_eq!(timestamp_ms("nonsense"), None);
    }

    #[test]
    fn unknown_session_has_no_files() {
        assert!(claude_log_for_session("00000000-no-such-session").is_none());
        assert!(rollout_for_session("00000000-no-such-session").is_none());
    }
}
