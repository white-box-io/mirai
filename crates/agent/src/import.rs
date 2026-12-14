//! First run only: copy the user's setup from T3 (`~/.t3`) and pointx4 (`~/.pointx4`) into `~/.mirai`.
//! Runs when `~/.mirai/agents.json` does not exist. Never overwrites a Mirai file and never writes to T3 or pointx4.

use anyhow::{Context, Result};
use paths::import_sources;
use serde_json::{Map, Value, json};
use std::collections::HashMap;
use std::path::Path;

use crate::brain::{self, Project};

#[derive(Debug, Default)]
pub struct ImportReport {
    pub copied: Vec<String>,
    pub skipped: Vec<String>,
}

pub fn is_needed() -> bool {
    !paths::agents_file().exists()
}

pub fn import_all() -> Result<ImportReport> {
    std::fs::create_dir_all(paths::mirai_dir()).context("create ~/.mirai")?;
    let mut report = ImportReport::default();
    let t3_settings = read_json(&import_sources::t3_settings_file());

    let agents = agents_from_t3(&t3_settings);
    write_new_file(&paths::agents_file(), &(serde_json::to_string_pretty(&agents)? + "\n"), &mut report);

    let projects = projects_from_t3(&t3_settings);
    if !paths::projects_file().exists() && !projects.is_empty() {
        brain::save_projects(&projects)?;
        report.copied.push(format!("{} projects", projects.len()));
    }

    let pointx4 = import_sources::pointx4_dir();
    for file_name in ["mcp.json", "rules.md", "threads.json", "preferences.json"] {
        copy_new_file(&pointx4.join(file_name), &paths::mirai_dir().join(file_name), &mut report);
    }
    copy_new_folder(&pointx4.join("templates"), &paths::templates_dir(), &mut report)?;
    copy_new_folder(&import_sources::t3_brain_dir(), &paths::brain_dir(), &mut report)?;
    Ok(report)
}

/// Only the keys Mirai reads: accounts and their limits. An empty list when T3 is missing.
fn agents_from_t3(t3_settings: &Value) -> Value {
    let pick = |key: &str, empty: Value| t3_settings.get(key).cloned().unwrap_or(empty);
    json!({
        "providerInstances": pick("providerInstances", Value::Object(Map::new())),
        "providerLimits": pick("providerLimits", Value::Array(Vec::new())),
    })
}

/// T3 projects that are not deleted, with their worker rules from T3's settings.
fn projects_from_t3(t3_settings: &Value) -> Vec<Project> {
    let rules = worker_rules_by_project(t3_settings);
    let database_path = import_sources::t3_database_file();
    let Ok(database) = rusqlite::Connection::open_with_flags(&database_path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY) else {
        return Vec::new();
    };
    let Ok(mut query) =
        database.prepare("select project_id, title, workspace_root from projection_projects where deleted_at is null order by updated_at desc")
    else {
        return Vec::new();
    };
    let rows = query.query_map([], |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?, row.get::<_, String>(2)?)));
    let Ok(rows) = rows else { return Vec::new() };
    rows.flatten()
        .map(|(project_id, title, folder)| Project { worker_rules: rules.get(&project_id).cloned().unwrap_or_default(), title, folder, pinned_files: Vec::new(), check_command: String::new() })
        .collect()
}

fn worker_rules_by_project(t3_settings: &Value) -> HashMap<String, String> {
    t3_settings
        .get("projectSettingsOverrides")
        .and_then(Value::as_object)
        .map(|overrides| {
            overrides
                .iter()
                .filter_map(|(project_id, value)| Some((project_id.clone(), value.get("workerRules")?.as_str()?.to_string())))
                .collect()
        })
        .unwrap_or_default()
}

fn read_json(path: &Path) -> Value {
    std::fs::read_to_string(path).ok().and_then(|text| serde_json::from_str(&text).ok()).unwrap_or_default()
}

fn write_new_file(target: &Path, content: &str, report: &mut ImportReport) {
    let name = file_label(target);
    if target.exists() {
        report.skipped.push(name);
    } else if std::fs::write(target, content).is_ok() {
        report.copied.push(name);
    }
}

fn copy_new_file(source: &Path, target: &Path, report: &mut ImportReport) {
    let name = file_label(target);
    if !source.exists() || target.exists() {
        report.skipped.push(name);
    } else if std::fs::copy(source, target).is_ok() {
        report.copied.push(name);
    }
}

/// Copies a whole folder, but only when the target folder does not exist yet.
fn copy_new_folder(source: &Path, target: &Path, report: &mut ImportReport) -> Result<()> {
    let name = file_label(target);
    if !source.is_dir() || target.exists() {
        report.skipped.push(name);
        return Ok(());
    }
    copy_folder(source, target)?;
    report.copied.push(name);
    Ok(())
}

fn copy_folder(source: &Path, target: &Path) -> Result<()> {
    std::fs::create_dir_all(target)?;
    for entry in std::fs::read_dir(source)? {
        let entry = entry?;
        let target_path = target.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy_folder(&entry.path(), &target_path)?;
        } else {
            std::fs::copy(entry.path(), target_path)?;
        }
    }
    Ok(())
}

fn file_label(path: &Path) -> String {
    path.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn agents_keep_only_accounts_and_limits() {
        let t3_settings = json!({
            "providerInstances": { "codex-02": { "driver": "codex" } },
            "providerLimits": [{ "instanceId": "codex-02" }],
            "theme": "dark"
        });
        let agents = agents_from_t3(&t3_settings);
        assert_eq!(agents["providerInstances"]["codex-02"]["driver"], "codex");
        assert_eq!(agents["providerLimits"][0]["instanceId"], "codex-02");
        assert!(agents.get("theme").is_none());
    }

    #[test]
    fn missing_t3_gives_empty_lists() {
        let agents = agents_from_t3(&Value::Null);
        assert_eq!(agents, json!({ "providerInstances": {}, "providerLimits": [] }));
    }

    #[test]
    fn worker_rules_come_from_overrides() {
        let t3_settings = json!({ "projectSettingsOverrides": { "p1": { "workerRules": "no ssh" }, "p2": {} } });
        let rules = worker_rules_by_project(&t3_settings);
        assert_eq!(rules.get("p1").map(String::as_str), Some("no ssh"));
        assert!(!rules.contains_key("p2"));
    }
}
