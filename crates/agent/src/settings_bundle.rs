//! Export and import of shareable settings as one JSON file, like VS Code's profiles.
//! In the file: MCP servers (and which project uses which), SSH connectors, worker rules, brain notes, look.
//! Never in the file: secrets, SSH key paths, or values of env vars and headers that look like passwords or keys.
//! Import merges: servers and connectors replace the ones with the same name, the rest stay; every file
//! it changes is copied to `<file>.bak` first.

use anyhow::{Context, Result, bail};
use serde_json::{Map, Value, json};
use std::path::{Path, PathBuf};

const FORMAT_VERSION: u64 = 1;
const SECRET_WORDS: [&str; 6] = ["pass", "secret", "token", "key", "auth", "pwd"];

/// What an import changed, for the notice.
#[derive(Debug, Default)]
pub struct ImportReport {
    pub servers: usize,
    pub connectors: usize,
    pub brain_notes: usize,
    pub rules: bool,
    pub look: bool,
}

impl ImportReport {
    pub fn summary(&self) -> String {
        let mut parts = vec![format!("{} MCP servers", self.servers), format!("{} connectors", self.connectors), format!("{} brain notes", self.brain_notes)];
        if self.rules {
            parts.push("worker rules".into());
        }
        if self.look {
            parts.push("look".into());
        }
        format!("imported {}", parts.join(", "))
    }
}

pub fn export(file: &Path) -> Result<()> {
    let bundle = json!({
        "mirai_settings": FORMAT_VERSION,
        "mcp": without_secrets(read_json(&paths::mcp_file())),
        "project_mcp": read_json(&paths::mirai_dir().join("project_mcp.json")),
        "connectors": office::connection::connectors().into_iter().map(shareable_connector).collect::<Vec<_>>(),
        "rules": std::fs::read_to_string(paths::rules_file()).unwrap_or_default(),
        "brain": brain_notes(),
        "look": look(),
    });
    std::fs::write(file, serde_json::to_vec_pretty(&bundle)?).with_context(|| format!("write {}", file.display()))
}

pub fn import(file: &Path) -> Result<ImportReport> {
    let text = std::fs::read_to_string(file).with_context(|| format!("read {}", file.display()))?;
    let bundle: Value = serde_json::from_str(&text).context("not a JSON file")?;
    if bundle.get("mirai_settings").and_then(Value::as_u64).is_none() {
        bail!("not a Mirai settings file");
    }
    let mut report = ImportReport::default();
    if let Some(servers) = bundle.pointer("/mcp/mcpServers").and_then(Value::as_object) {
        report.servers = merge_object_file(&paths::mcp_file(), "mcpServers", servers)?;
    }
    if let Some(projects) = bundle.pointer("/project_mcp/projects").and_then(Value::as_object) {
        merge_object_file(&paths::mirai_dir().join("project_mcp.json"), "projects", projects)?;
    }
    if let Some(connectors) = bundle.get("connectors").and_then(Value::as_array) {
        report.connectors = import_connectors(connectors)?;
    }
    if let Some(rules) = bundle.get("rules").and_then(Value::as_str).filter(|rules| !rules.trim().is_empty()) {
        write_with_backup(&paths::rules_file(), rules.as_bytes())?;
        report.rules = true;
    }
    if let Some(notes) = bundle.get("brain").and_then(Value::as_object) {
        report.brain_notes = import_brain(notes)?;
    }
    if let Some(look) = bundle.get("look").and_then(Value::as_object) {
        import_look(look);
        report.look = true;
    }
    Ok(report)
}

fn read_json(path: &Path) -> Value {
    std::fs::read_to_string(path).ok().and_then(|text| serde_json::from_str(&text).ok()).unwrap_or(Value::Null)
}

fn looks_secret(name: &str) -> bool {
    let lower = name.to_lowercase();
    SECRET_WORDS.iter().any(|word| lower.contains(word))
}

/// Blanks env and header values whose names look like secrets. `secret:<name>` references stay: they hold no secret.
fn without_secrets(mut mcp: Value) -> Value {
    let Some(servers) = mcp.get_mut("mcpServers").and_then(Value::as_object_mut) else { return mcp };
    for server in servers.values_mut() {
        for section in ["env", "headers"] {
            let Some(pairs) = server.get_mut(section).and_then(Value::as_object_mut) else { continue };
            for (name, value) in pairs.iter_mut() {
                let is_reference = value.as_str().is_some_and(|text| text.starts_with("secret:"));
                if looks_secret(name) && !is_reference {
                    *value = json!("");
                }
            }
        }
    }
    mcp
}

/// Each person has their own SSH key, so the path stays home.
fn shareable_connector(mut connector: office::connection::Connector) -> office::connection::Connector {
    connector.key_path.clear();
    connector
}

fn import_connectors(connectors: &[Value]) -> Result<usize> {
    let existing = office::connection::connectors();
    let mut count = 0;
    for value in connectors {
        let Ok(mut connector) = serde_json::from_value::<office::connection::Connector>(value.clone()) else { continue };
        if let Some(mine) = existing.iter().find(|mine| mine.id == connector.id) {
            connector.key_path = mine.key_path.clone();
        }
        office::connection::save_connector(&connector)?;
        count += 1;
    }
    Ok(count)
}

/// Adds or replaces `section`'s entries in a JSON file, keeping the others.
fn merge_object_file(path: &Path, section: &str, entries: &Map<String, Value>) -> Result<usize> {
    let mut file = match read_json(path) {
        Value::Object(map) => Value::Object(map),
        _ => json!({}),
    };
    if !file.get(section).is_some_and(Value::is_object) {
        file[section] = json!({});
    }
    let target = file[section].as_object_mut().context("section is not an object")?;
    for (name, value) in entries {
        let mut value = value.clone();
        if let Some(mine) = target.get(name) {
            keep_my_blanked_values(&mut value, mine);
        }
        target.insert(name.clone(), value);
    }
    write_with_backup(path, &serde_json::to_vec_pretty(&file)?)?;
    Ok(entries.len())
}

/// Exports blank secrets, so an empty text in the import never overwrites a value this computer already has.
fn keep_my_blanked_values(incoming: &mut Value, mine: &Value) {
    match (incoming, mine) {
        (Value::Object(incoming), Value::Object(mine)) => {
            for (name, value) in incoming.iter_mut() {
                if let Some(my_value) = mine.get(name) {
                    keep_my_blanked_values(value, my_value);
                }
            }
        }
        (incoming @ Value::String(_), Value::String(my_text)) if incoming.as_str() == Some("") && !my_text.is_empty() => {
            *incoming = Value::String(my_text.clone());
        }
        _ => {}
    }
}

fn write_with_backup(path: &Path, contents: &[u8]) -> Result<()> {
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder)?;
    }
    if path.exists() {
        let mut backup = path.as_os_str().to_owned();
        backup.push(".bak");
        std::fs::copy(path, PathBuf::from(backup))?;
    }
    std::fs::write(path, contents).with_context(|| format!("write {}", path.display()))
}

/// Every `.md` file under the brain folder, keyed by its path inside it (forward slashes).
fn brain_notes() -> Map<String, Value> {
    let root = paths::brain_dir();
    let mut notes = Map::new();
    let mut folders = vec![root.clone()];
    while let Some(folder) = folders.pop() {
        let Ok(entries) = std::fs::read_dir(&folder) else { continue };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                folders.push(path);
            } else if path.extension().is_some_and(|extension| extension == "md") {
                let (Ok(relative), Ok(text)) = (path.strip_prefix(&root), std::fs::read_to_string(&path)) else { continue };
                notes.insert(relative.to_string_lossy().replace('\\', "/"), json!(text));
            }
        }
    }
    notes
}

fn import_brain(notes: &Map<String, Value>) -> Result<usize> {
    let root = paths::brain_dir();
    let mut count = 0;
    for (relative, text) in notes {
        let Some(text) = text.as_str() else { continue };
        if !is_safe_relative(relative) {
            continue;
        }
        write_with_backup(&root.join(relative), text.as_bytes())?;
        count += 1;
    }
    Ok(count)
}

/// A note path from a file someone sent: no `..`, no drive, no leading slash.
fn is_safe_relative(relative: &str) -> bool {
    let path = Path::new(relative);
    !relative.is_empty() && path.is_relative() && path.components().all(|part| matches!(part, std::path::Component::Normal(_)))
}

fn look() -> Value {
    let preferences = crate::store::load_preferences();
    json!({
        "dark_theme_name": preferences.dark_theme_name,
        "light_theme_name": preferences.light_theme_name,
        "icon_theme_name": preferences.icon_theme_name,
        "editor_no_wrap": preferences.editor_no_wrap,
        "editor_tab_size": preferences.editor_tab_size,
        "editor_show_whitespace": preferences.editor_show_whitespace,
        "editor_preview_tabs_off": preferences.editor_preview_tabs_off,
        "format_on_save_off": preferences.format_on_save_off,
        "project_panel_side": preferences.project_panel_side,
    })
}

fn import_look(look: &Map<String, Value>) {
    let mut preferences = crate::store::load_preferences();
    let text = |key: &str| look.get(key).and_then(Value::as_str).map(String::from);
    let flag = |key: &str| look.get(key).and_then(Value::as_bool);
    if let Some(name) = text("dark_theme_name") {
        preferences.dark_theme_name = name;
    }
    if let Some(name) = text("light_theme_name") {
        preferences.light_theme_name = name;
    }
    if let Some(name) = text("icon_theme_name") {
        preferences.icon_theme_name = name;
    }
    if let Some(side) = text("project_panel_side") {
        preferences.project_panel_side = side;
    }
    if let Some(size) = look.get("editor_tab_size").and_then(Value::as_u64) {
        preferences.editor_tab_size = size as usize;
    }
    preferences.editor_no_wrap = flag("editor_no_wrap").unwrap_or(preferences.editor_no_wrap);
    preferences.editor_show_whitespace = flag("editor_show_whitespace").unwrap_or(preferences.editor_show_whitespace);
    preferences.editor_preview_tabs_off = flag("editor_preview_tabs_off").unwrap_or(preferences.editor_preview_tabs_off);
    preferences.format_on_save_off = flag("format_on_save_off").unwrap_or(preferences.format_on_save_off);
    crate::store::save_preferences(&preferences);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn secret_looking_values_are_blanked() {
        let mcp = json!({ "mcpServers": { "db": { "command": "node", "env": { "MYSQL_HOST": "localhost", "MYSQL_PASSWORD": "hunter2", "API_KEY": "secret:db-key" } } } });
        let cleaned = without_secrets(mcp);
        let env = &cleaned["mcpServers"]["db"]["env"];
        assert_eq!(env["MYSQL_HOST"], "localhost");
        assert_eq!(env["MYSQL_PASSWORD"], "");
        assert_eq!(env["API_KEY"], "secret:db-key");
    }

    #[test]
    fn import_keeps_secrets_the_export_blanked() {
        let mut incoming = json!({ "command": "node", "env": { "TOKEN": "", "HOST": "new" } });
        let mine = json!({ "command": "old", "env": { "TOKEN": "abc", "HOST": "old" } });
        keep_my_blanked_values(&mut incoming, &mine);
        assert_eq!(incoming, json!({ "command": "node", "env": { "TOKEN": "abc", "HOST": "new" } }));
    }

    #[test]
    fn brain_paths_from_a_file_stay_inside() {
        assert!(is_safe_relative("ui/mistakes.md"));
        assert!(!is_safe_relative("../rules.md"));
        assert!(!is_safe_relative("C:/x.md"));
        assert!(!is_safe_relative("/x.md"));
        assert!(!is_safe_relative(""));
    }
}
