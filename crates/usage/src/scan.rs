//! Finds and parses the usage logs. Each source yields `(key, UsageRow)`; the key makes re-reading a file safe
//! (a row is stored once even when a log repeats a message).

use anyhow::Result;
use serde_json::Value;
use std::path::{Path, PathBuf};

use crate::UsageRow;
use crate::store::{self, FileStamp};

fn home() -> PathBuf {
    PathBuf::from(std::env::var("USERPROFILE").unwrap_or_default())
}

/// UTC time → local day.
fn local_day_from_iso(iso: &str) -> Option<String> {
    let time = chrono::DateTime::parse_from_rfc3339(iso).ok()?;
    Some(time.with_timezone(&chrono::Local).format("%Y-%m-%d").to_string())
}

fn local_day_from_millis(millis: i64) -> Option<String> {
    let time = chrono::DateTime::from_timestamp_millis(millis)?;
    Some(time.with_timezone(&chrono::Local).format("%Y-%m-%d").to_string())
}

fn files_with_extension(folder: &Path, extension: &str, found: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(folder) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            files_with_extension(&path, extension, found);
        } else if path.extension().is_some_and(|found_extension| found_extension == extension) {
            found.push(path);
        }
    }
}

fn number(value: &Value, pointer: &str) -> u64 {
    value.pointer(pointer).and_then(Value::as_u64).unwrap_or(0)
}

/// Claude Code: `~/.claude/projects/**/*.jsonl`, assistant lines with `message.usage`.
pub fn parse_claude(text: &str) -> Vec<(String, UsageRow)> {
    text.lines()
        .filter(|line| line.contains("\"usage\""))
        .filter_map(|line| serde_json::from_str::<Value>(line).ok())
        .filter_map(|record| {
            let message = record.get("message")?;
            let usage = message.get("usage")?;
            let key = format!("claude:{}:{}", message.get("id").and_then(Value::as_str).unwrap_or_default(), record.get("requestId").and_then(Value::as_str).unwrap_or_default());
            let row = UsageRow {
                day: local_day_from_iso(record.get("timestamp")?.as_str()?)?,
                provider: "claude".into(),
                model: message.get("model").and_then(Value::as_str).unwrap_or("claude").to_string(),
                input: number(usage, "/input_tokens"),
                cache_read: number(usage, "/cache_read_input_tokens"),
                cache_write: number(usage, "/cache_creation_input_tokens"),
                output: number(usage, "/output_tokens"),
                reported_cost: None,
            };
            (row.total_tokens() > 0 && row.model != "<synthetic>").then_some((key, row))
        })
        .collect()
}

/// Codex: `<CODEX_HOME>/sessions/**/*.jsonl`. `turn_context` names the model; each `token_count` event carries the
/// last call's tokens (`input_tokens` includes cached input).
pub fn parse_codex(text: &str, file_key: &str) -> Vec<(String, UsageRow)> {
    let mut model = "codex".to_string();
    let mut rows = Vec::new();
    for (line_number, line) in text.lines().enumerate() {
        if !line.contains("turn_context") && !line.contains("token_count") {
            continue;
        }
        let Ok(record) = serde_json::from_str::<Value>(line) else { continue };
        let payload = record.get("payload").cloned().unwrap_or_default();
        if record.get("type").and_then(Value::as_str) == Some("turn_context") {
            if let Some(name) = payload.get("model").and_then(Value::as_str) {
                model = name.to_string();
            }
            continue;
        }
        if payload.get("type").and_then(Value::as_str) != Some("token_count") {
            continue;
        }
        let Some(last) = payload.pointer("/info/last_token_usage") else { continue };
        let Some(day) = record.get("timestamp").and_then(Value::as_str).and_then(local_day_from_iso) else { continue };
        let cached = number(last, "/cached_input_tokens");
        let row = UsageRow {
            day,
            provider: "codex".into(),
            model: model.clone(),
            input: number(last, "/input_tokens").saturating_sub(cached),
            cache_read: cached,
            cache_write: number(last, "/cache_write_input_tokens"),
            output: number(last, "/output_tokens"),
            reported_cost: None,
        };
        if row.total_tokens() > 0 {
            rows.push((format!("codex:{file_key}:{line_number}"), row));
        }
    }
    rows
}

/// OpenCode: `opencode.db`, assistant messages with `tokens` and OpenCode's own `cost`.
fn parse_opencode(database_path: &Path) -> Result<Vec<(String, UsageRow)>> {
    let database = rusqlite::Connection::open_with_flags(database_path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY | rusqlite::OpenFlags::SQLITE_OPEN_NO_MUTEX)?;
    let mut query = database.prepare("select id, data from message where data like '%\"tokens\"%'")?;
    let rows = query.query_map([], |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?)))?;
    Ok(rows
        .flatten()
        .filter_map(|(id, data)| {
            let message: Value = serde_json::from_str(&data).ok()?;
            let tokens = message.get("tokens")?;
            let model = format!(
                "{}/{}",
                message.get("providerID").and_then(Value::as_str).unwrap_or("opencode"),
                message.get("modelID").and_then(Value::as_str).unwrap_or("model")
            );
            let row = UsageRow {
                day: local_day_from_millis(message.pointer("/time/created")?.as_i64()?)?,
                provider: "opencode".into(),
                model,
                input: number(tokens, "/input"),
                cache_read: number(tokens, "/cache/read"),
                cache_write: number(tokens, "/cache/write"),
                output: number(tokens, "/output") + number(tokens, "/reasoning"),
                reported_cost: message.get("cost").and_then(Value::as_f64),
            };
            (row.total_tokens() > 0).then(|| (format!("opencode:{id}"), row))
        })
        .collect())
}

fn codex_homes() -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(home()) else { return Vec::new() };
    entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.file_name().is_some_and(|name| name.to_string_lossy() == ".codex" || name.to_string_lossy().starts_with(".codex-")))
        .collect()
}

/// Every OpenCode data folder: the default one and each account's (`~/.opencode-NN`).
fn opencode_databases() -> Vec<PathBuf> {
    let mut found = vec![home().join(".local").join("share").join("opencode").join("opencode.db")];
    if let Ok(entries) = std::fs::read_dir(home()) {
        for entry in entries.flatten() {
            if entry.file_name().to_string_lossy().starts_with(".opencode-") {
                found.push(entry.path().join("opencode").join("opencode.db"));
            }
        }
    }
    found.into_iter().filter(|path| path.exists()).collect()
}

/// Re-reads every log whose size or time changed since the last refresh. Returns how many files were read.
pub fn refresh() -> Result<usize> {
    let database = store::open()?;
    let mut read = 0;
    let mut claude_files = Vec::new();
    files_with_extension(&home().join(".claude").join("projects"), "jsonl", &mut claude_files);
    for file in claude_files {
        read += store::refresh_file(&database, &file, || Ok(parse_claude(&std::fs::read_to_string(&file)?)))?;
    }
    for codex_home in codex_homes() {
        let mut files = Vec::new();
        files_with_extension(&codex_home.join("sessions"), "jsonl", &mut files);
        files_with_extension(&codex_home.join("archived_sessions"), "jsonl", &mut files);
        for file in files {
            let file_key = file.to_string_lossy().into_owned();
            read += store::refresh_file(&database, &file, || Ok(parse_codex(&std::fs::read_to_string(&file)?, &file_key)))?;
        }
    }
    for opencode_database in opencode_databases() {
        // The write-ahead log changes before the main file, so both are part of its stamp.
        let wal = opencode_database.with_extension("db-wal");
        let stamp = FileStamp::of(&opencode_database).combined(FileStamp::of(&wal));
        read += store::refresh_with_stamp(&database, &opencode_database, stamp, || parse_opencode(&opencode_database))?;
    }
    Ok(read)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn claude_lines_become_rows_once_per_message() {
        let line = r#"{"type":"assistant","requestId":"r1","timestamp":"2026-11-22T10:00:00Z","message":{"id":"m1","model":"claude-opus-5-5","usage":{"input_tokens":10,"cache_read_input_tokens":100,"cache_creation_input_tokens":5,"output_tokens":20}}}"#;
        let rows = parse_claude(&format!("{line}\n{line}\n"));
        assert_eq!(rows.len(), 2, "both lines parse; the store keeps one per key");
        assert_eq!(rows[0].0, rows[1].0);
        assert_eq!(rows[0].1.total_tokens(), 135);
    }

    #[test]
    fn codex_uses_turn_context_model_and_splits_cached_input() {
        let text = [
            r#"{"type":"turn_context","payload":{"model":"gpt-6-luna"}}"#,
            r#"{"timestamp":"2026-11-22T10:00:00Z","type":"event_msg","payload":{"type":"token_count","info":{"last_token_usage":{"input_tokens":1000,"cached_input_tokens":800,"output_tokens":50}}}}"#,
        ]
        .join("\n");
        let rows = parse_codex(&text, "f");
        assert_eq!(rows.len(), 1);
        let row = &rows[0].1;
        assert_eq!((row.model.as_str(), row.input, row.cache_read, row.output), ("gpt-6-luna", 200, 800, 50));
    }
}
