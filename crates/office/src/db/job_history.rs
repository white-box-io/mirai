//! Finished pull and import jobs, kept in `~/.mirai/db-job-history.json` so the Pull tab remembers them.

use anyhow::Result;
use serde::{Deserialize, Serialize};

use super::templates::write_json_atomic;

pub const HISTORY_LIMIT: usize = 50;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FinishedRecord {
    pub title: String,
    pub subtitle: String,
    /// "Done", "Failed" or "Cancelled".
    pub label: String,
    pub detail: String,
    /// Unix seconds.
    pub finished_at: i64,
}

fn history_file() -> std::path::PathBuf {
    paths::mirai_dir().join("db-job-history.json")
}

pub fn load() -> Vec<FinishedRecord> {
    let text = std::fs::read_to_string(history_file()).unwrap_or_default();
    let mut records: Vec<FinishedRecord> = serde_json::from_str(&text).unwrap_or_default();
    let skip = records.len().saturating_sub(HISTORY_LIMIT);
    records.split_off(skip)
}

/// Keeps the newest `HISTORY_LIMIT` records. `records` is oldest first.
pub fn save(records: &[FinishedRecord]) -> Result<()> {
    let skip = records.len().saturating_sub(HISTORY_LIMIT);
    write_json_atomic(&history_file(), &records[skip..].to_vec())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn record_round_trips_through_json() {
        let record = FinishedRecord { title: "Pull shop".into(), subtitle: "live".into(), label: "Done".into(), detail: String::new(), finished_at: 5 };
        let text = serde_json::to_string(&vec![record.clone()]).unwrap();
        let back: Vec<FinishedRecord> = serde_json::from_str(&text).unwrap();
        assert_eq!(back, vec![record]);
    }
}
