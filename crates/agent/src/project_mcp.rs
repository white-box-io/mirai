//! Per-project MCP server assignments: ~/.mirai/project_mcp.json.
//! Each project picks which library servers it uses; agents in that project get exactly those.

use anyhow::{Context, Result};
use serde_json::{json, Value};

use crate::mcp_router::ServerEntry;

fn config_path() -> std::path::PathBuf {
    paths::mirai_dir().join("project_mcp.json")
}

/// Load the raw JSON from disk, returning an empty object on any error.
fn load_config() -> Value {
    std::fs::read_to_string(config_path())
        .ok()
        .and_then(|text| serde_json::from_str::<Value>(&text).ok())
        .unwrap_or_else(|| json!({ "projects": {} }))
}

/// The server names assigned to `folder`, matched with `projects::same_folder`.
/// Returns `None` when the folder has no entry in the file.
pub fn assigned(folder: &str) -> Option<Vec<String>> {
    assigned_from_config(folder, &load_config())
}

pub fn assigned_from_config(folder: &str, config: &Value) -> Option<Vec<String>> {
    let projects = config.get("projects")?.as_object()?;
    let entry = projects
        .iter()
        .find(|(key, _)| crate::projects::same_folder(key, folder))?;
    let names = entry.1.as_array()?.iter().filter_map(|item| item.as_str().map(str::to_string)).collect();
    Some(names)
}

/// Atomically write the assignment for `folder`, keeping every other project's entry.
pub fn set_assigned(folder: &str, names: &[String]) -> Result<()> {
    write_assignment(folder, Some(names))
}

/// The project goes back to the default list (every library server that is switched on).
pub fn clear_assigned(folder: &str) -> Result<()> {
    write_assignment(folder, None)
}

fn write_assignment(folder: &str, names: Option<&[String]>) -> Result<()> {
    write_folder_entry("projects", folder, names.map(|names| json!(names)))
}

/// One folder's value in a section of the file (`projects`, `worker_mirai_tools`); None removes it.
pub(crate) fn read_folder_entry(section: &str, folder: &str) -> Option<Value> {
    let config = load_config();
    config.get(section)?.as_object()?.iter().find(|(key, _)| crate::projects::same_folder(key, folder)).map(|(_, value)| value.clone())
}

pub(crate) fn write_folder_entry(section: &str, folder: &str, value: Option<Value>) -> Result<()> {
    let path = config_path();
    let mut config = load_config();
    if !config.get(section).is_some_and(Value::is_object) {
        config[section] = json!({});
    }
    let entries = config[section].as_object_mut().context("section is not an object")?;
    let old_key = entries.keys().find(|key| crate::projects::same_folder(key, folder)).cloned();
    if let Some(old_key) = old_key {
        entries.remove(&old_key);
    }
    if let Some(value) = value {
        entries.insert(folder.to_string(), value);
    }
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let temporary = path.with_extension("json.tmp");
    std::fs::write(&temporary, serde_json::to_vec_pretty(&config)?)?;
    std::fs::rename(temporary, &path).context("rename project_mcp.json")?;
    Ok(())
}

/// The effective server list for `folder`:
/// - `assigned` is `Some(names)`: return library entries with those names (ignoring `disabled`; skip unknown).
/// - `assigned` is `None`: return library entries where `disabled == false` (today's behaviour).
pub fn servers_for(folder: &str) -> Vec<ServerEntry> {
    let all = crate::mcp_router::load();
    servers_for_from_entries(folder, &all, &load_config())
}

pub fn servers_for_from_entries(folder: &str, all: &[ServerEntry], config: &Value) -> Vec<ServerEntry> {
    match assigned_from_config(folder, config) {
        Some(names) => names
            .iter()
            .filter_map(|name| {
                let found = all.iter().find(|entry| entry.name == *name).cloned();
                if found.is_none() {
                    log_missing_once(folder, name);
                }
                found
            })
            .collect(),
        None => all.iter().filter(|entry| !entry.disabled).cloned().collect(),
    }
}

/// A project names a server the library (~/.mirai/mcp.json) no longer has: say it once, never drop it silently.
fn log_missing_once(folder: &str, name: &str) {
    static LOGGED: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());
    const MAX_LOGGED: usize = 256;
    let key = format!("{folder}|{name}");
    let mut logged = LOGGED.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    if !logged.contains(&key) {
        eprintln!("mirai: project {folder} uses MCP server {name}, which is not in ~/.mirai/mcp.json; its workers do not get it");
        if logged.len() >= MAX_LOGGED {
            logged.remove(0);
        }
        logged.push(key);
    }
}

/// Replace each `secret:<name>` value in an env or headers list with the stored secret.
/// Missing secrets become empty strings; secret values are never logged.
pub fn resolve_secrets(pairs: Vec<(String, String)>) -> Vec<(String, String)> {
    pairs
        .into_iter()
        .map(|(key, value)| {
            let resolved = if let Some(secret_name) = value.strip_prefix("secret:") {
                office::secrets::read(secret_name).unwrap_or_default()
            } else {
                value
            };
            (key, resolved)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mcp_router::{ServerEntry, ServerKind};
    use serde_json::json;

    fn entry(name: &str, disabled: bool) -> ServerEntry {
        ServerEntry {
            name: name.to_string(),
            kind: ServerKind::Http { url: format!("http://example/{name}"), headers: vec![] },
            disabled,
            blocked_tools: vec![],
        }
    }

    #[test]
    fn no_entry_returns_enabled_servers() {
        let all = vec![entry("alpha", false), entry("beta", true)];
        let config = json!({ "projects": {} });
        let result = servers_for_from_entries("F:/some/project", &all, &config);
        assert_eq!(result.len(), 1);
        assert_eq!(result[0].name, "alpha");
    }

    #[test]
    fn assigned_names_ignore_disabled_flag() {
        let all = vec![entry("alpha", false), entry("beta", true)];
        let config = json!({ "projects": { "F:/my/project": ["beta"] } });
        let result = servers_for_from_entries("F:/my/project", &all, &config);
        assert_eq!(result.len(), 1);
        assert_eq!(result[0].name, "beta");
    }

    #[test]
    fn unknown_names_are_skipped() {
        let all = vec![entry("alpha", false)];
        let config = json!({ "projects": { "F:/p": ["alpha", "ghost"] } });
        let result = servers_for_from_entries("F:/p", &all, &config);
        assert_eq!(result.len(), 1);
        assert_eq!(result[0].name, "alpha");
    }

    #[test]
    fn assigned_from_config_reads_names() {
        let config = json!({ "projects": { "F:/work/app": ["mysql-mcp", "remote-sync"] } });
        let names = assigned_from_config("F:/work/app", &config).unwrap();
        assert_eq!(names, vec!["mysql-mcp", "remote-sync"]);
    }

    #[test]
    fn assigned_from_config_none_for_missing_folder() {
        let config = json!({ "projects": {} });
        assert!(assigned_from_config("F:/other", &config).is_none());
    }

    #[test]
    fn resolve_secrets_leaves_plain_values() {
        let pairs = vec![("KEY".to_string(), "plain-value".to_string())];
        let result = resolve_secrets(pairs);
        assert_eq!(result[0].1, "plain-value");
    }
}
