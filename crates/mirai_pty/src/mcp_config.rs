//! Merges Mirai's MCP servers into the running user's Antigravity config (`~/.gemini/config/mcp_config.json`).
//! Other entries stay. The handed-over file is deleted after reading.

#![cfg_attr(not(windows), allow(dead_code))]

use serde_json::{Value, json};
use std::path::{Path, PathBuf};

pub fn merge(config: &mut Value, servers: &Value) {
    if !config.get("mcpServers").is_some_and(Value::is_object) {
        config["mcpServers"] = json!({});
    }
    let (Some(target), Some(source)) = (config["mcpServers"].as_object_mut(), servers.get("mcpServers").and_then(Value::as_object)) else { return };
    for (name, entry) in source {
        target.insert(name.clone(), entry.clone());
    }
}

fn config_path() -> PathBuf {
    PathBuf::from(std::env::var("USERPROFILE").unwrap_or_default()).join(".gemini/config/mcp_config.json")
}

pub fn merge_file(handed_over: &Path) -> Result<(), String> {
    let text = std::fs::read_to_string(handed_over).map_err(|error| format!("read {}: {error}", handed_over.display()))?;
    let _ = std::fs::remove_file(handed_over);
    let servers: Value = serde_json::from_str(&text).map_err(|error| format!("parse MCP file: {error}"))?;
    let path = config_path();
    let mut config: Value = std::fs::read_to_string(&path).ok().and_then(|text| serde_json::from_str(&text).ok()).unwrap_or_else(|| json!({}));
    merge(&mut config, &servers);
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder).map_err(|error| format!("create {}: {error}", folder.display()))?;
    }
    let text = serde_json::to_string_pretty(&config).unwrap_or_default() + "\n";
    std::fs::write(&path, text).map_err(|error| format!("write {}: {error}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_other_servers_and_replaces_same_name() {
        let mut config = json!({ "mcpServers": { "figma": { "command": "npx" }, "mirai": { "serverUrl": "old" } } });
        merge(&mut config, &json!({ "mcpServers": { "mirai": { "serverUrl": "new" } } }));
        assert_eq!(config["mcpServers"]["figma"]["command"], "npx");
        assert_eq!(config["mcpServers"]["mirai"]["serverUrl"], "new");
    }
}
