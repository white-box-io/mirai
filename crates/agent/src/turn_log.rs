//! Every finished worker turn, one JSON line in `~/.mirai/turns.jsonl`, and the scorecard built from it:
//! per provider and account, how often turns succeed, how long they take, and how many fix rounds work needs.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::io::Write;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct TurnRecord {
    /// Unix seconds when the turn ended.
    pub ended_at: u64,
    pub thread_id: String,
    pub agent_id: String,
    pub provider: String,
    pub model: String,
    pub seconds: f32,
    pub ok: bool,
    /// Turn number in its thread (1 = the task, 2+ = fixes / follow-ups).
    pub turn: usize,
    pub files_changed: usize,
    /// Tool calls in this turn. The read fields below are 0 in lines written before they existed.
    #[serde(default)]
    pub tool_calls: usize,
    /// Read tool calls that named a file.
    #[serde(default)]
    pub reads: usize,
    #[serde(default)]
    pub unique_reads: usize,
    /// Reads of the same file range whose content had not changed since the last read in this turn.
    #[serde(default)]
    pub rereads: usize,
    #[serde(default)]
    pub read_bytes: u64,
    /// Ended by a usage limit.
    #[serde(default)]
    pub limited: bool,
}

fn log_file() -> std::path::PathBuf {
    paths::mirai_dir().join("turns.jsonl")
}

const MAX_LOG_BYTES: u64 = 2 * 1024 * 1024;

type LogStamp = (std::time::SystemTime, u64);

static READ_CACHE: std::sync::Mutex<Option<(LogStamp, Vec<TurnRecord>)>> = std::sync::Mutex::new(None);

fn log_stamp(path: &std::path::Path) -> Option<LogStamp> {
    let meta = std::fs::metadata(path).ok()?;
    Some((meta.modified().ok()?, meta.len()))
}

fn keep_newest_half(path: &std::path::Path) {
    let Ok(text) = std::fs::read_to_string(path) else { return };
    let lines: Vec<&str> = text.lines().collect();
    let mut kept = lines[lines.len() / 2..].join("\n");
    kept.push('\n');
    let temporary = path.with_extension("jsonl.tmp");
    if std::fs::write(&temporary, kept).is_ok() {
        let _ = std::fs::rename(&temporary, path);
    }
}

pub fn append(record: &TurnRecord) {
    let Ok(line) = serde_json::to_string(record) else { return };
    let _ = std::fs::create_dir_all(paths::mirai_dir());
    let path = log_file();
    if let Ok(mut file) = std::fs::OpenOptions::new().create(true).append(true).open(&path) {
        let _ = writeln!(file, "{line}");
    }
    if log_stamp(&path).is_some_and(|(_, length)| length > MAX_LOG_BYTES) {
        keep_newest_half(&path);
    }
}

pub fn read_all() -> Vec<TurnRecord> {
    let path = log_file();
    let stamp = log_stamp(&path);
    let mut cache = READ_CACHE.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    if let (Some(stamp), Some((cached_stamp, records))) = (stamp, cache.as_ref())
        && stamp == *cached_stamp
    {
        return records.clone();
    }
    let records: Vec<TurnRecord> = std::fs::read_to_string(&path).map(|text| text.lines().filter_map(|line| serde_json::from_str(line).ok()).collect()).unwrap_or_default();
    *cache = stamp.map(|stamp| (stamp, records.clone()));
    records
}

type WeekScores = (LogStamp, u64, std::sync::Arc<BTreeMap<String, Score>>);
static WEEK_SCORES_CACHE: std::sync::Mutex<Option<WeekScores>> = std::sync::Mutex::new(None);

/// Scores per account over the last 7 days. Rebuilt only when the log changed or the hour turned,
/// so choosing a worker does not copy and re-count the whole log each time.
pub fn week_scores_by_agent() -> std::sync::Arc<BTreeMap<String, Score>> {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|elapsed| elapsed.as_secs()).unwrap_or(0);
    let hour = now / 3600;
    let stamp = log_stamp(&log_file());
    let mut cache = WEEK_SCORES_CACHE.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    if let (Some(stamp), Some((cached_stamp, cached_hour, scores))) = (stamp, cache.as_ref())
        && stamp == *cached_stamp
        && hour == *cached_hour
    {
        return scores.clone();
    }
    let scores = std::sync::Arc::new(scorecard(&read_all(), now.saturating_sub(7 * 86_400), |record| record.agent_id.clone()));
    *cache = stamp.map(|stamp| (stamp, hour, scores.clone()));
    scores
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Score {
    pub tasks: usize,
    pub turns: usize,
    pub ok_turns: usize,
    pub limited_turns: usize,
    pub total_seconds: f32,
    pub total_reads: usize,
    pub total_rereads: usize,
    /// Turns after the first in a thread.
    pub follow_ups: usize,
}

impl Score {
    pub fn success_rate(&self) -> f32 {
        if self.turns == 0 { 0.0 } else { self.ok_turns as f32 / self.turns as f32 }
    }

    pub fn average_seconds(&self) -> f32 {
        if self.turns == 0 { 0.0 } else { self.total_seconds / self.turns as f32 }
    }

    /// Fix rounds per task.
    pub fn fixes_per_task(&self) -> f32 {
        if self.tasks == 0 { 0.0 } else { self.follow_ups as f32 / self.tasks as f32 }
    }

    /// Share of reads that re-read an unchanged file: the waste a project brain should remove.
    pub fn reread_rate(&self) -> f32 {
        if self.total_reads == 0 { 0.0 } else { self.total_rereads as f32 / self.total_reads as f32 }
    }

    fn add(&mut self, record: &TurnRecord) {
        self.turns += 1;
        if record.turn <= 1 {
            self.tasks += 1;
        } else {
            self.follow_ups += 1;
        }
        if record.ok {
            self.ok_turns += 1;
        }
        if record.limited {
            self.limited_turns += 1;
        }
        self.total_seconds += record.seconds;
        self.total_reads += record.reads;
        self.total_rereads += record.rereads;
    }
}

/// Scores grouped by `key` (provider or agent id), over turns that ended after `since` (unix seconds).
pub fn scorecard(records: &[TurnRecord], since: u64, key: impl Fn(&TurnRecord) -> String) -> BTreeMap<String, Score> {
    let mut scores: BTreeMap<String, Score> = BTreeMap::new();
    for record in records.iter().filter(|record| record.ended_at >= since) {
        scores.entry(key(record)).or_default().add(record);
    }
    scores
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scores_count_tasks_fixes_and_success() {
        let record = |provider: &str, turn: usize, ok: bool, seconds: f32| TurnRecord { provider: provider.into(), turn, ok, seconds, ended_at: 100, ..Default::default() };
        let records = vec![record("codex", 1, true, 10.0), record("codex", 2, true, 20.0), record("kiro", 1, false, 5.0)];
        let scores = scorecard(&records, 0, |record| record.provider.clone());
        let codex = &scores["codex"];
        assert_eq!((codex.tasks, codex.follow_ups, codex.turns), (1, 1, 2));
        assert_eq!(codex.average_seconds(), 15.0);
        assert_eq!(codex.fixes_per_task(), 1.0);
        assert_eq!(scores["kiro"].success_rate(), 0.0);
        assert!(scorecard(&records, 200, |record| record.provider.clone()).is_empty());
    }

    #[test]
    fn old_lines_without_read_counts_still_parse() {
        let line = r#"{"ended_at":1,"thread_id":"t","agent_id":"a","provider":"p","model":"m","seconds":1.0,"ok":true,"turn":1,"files_changed":0}"#;
        let record: TurnRecord = serde_json::from_str(line).unwrap();
        assert_eq!((record.reads, record.rereads, record.tool_calls), (0, 0, 0));
    }

    #[test]
    fn scores_sum_reads_and_rereads() {
        let record = |reads: usize, rereads: usize| TurnRecord { provider: "codex".into(), reads, rereads, ended_at: 100, ..Default::default() };
        let scores = scorecard(&[record(10, 4), record(10, 1)], 0, |record| record.provider.clone());
        assert_eq!((scores["codex"].total_reads, scores["codex"].total_rereads), (20, 5));
        assert_eq!(scores["codex"].reread_rate(), 0.25);
    }
}
