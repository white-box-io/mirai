//! What extensions declare in package.json that Mirai shows: view containers (an activity bar icon each), their
//! views, commands with titles (for the command list and view title buttons), and keybindings.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use serde_json::Value;
use vscode_exthost::scan::ScannedExtension;

use crate::when;

#[derive(Debug, Clone)]
pub struct ViewContainer {
    /// `contributes.viewsContainers.<location>[].id`.
    pub id: String,
    pub title: String,
    /// The icon file, when the extension names one inside its folder.
    pub icon: Option<PathBuf>,
    pub when: String,
    pub extension_id: String,
    pub views: Vec<ContributedView>,
}

#[derive(Debug, Clone)]
pub struct ContributedView {
    pub id: String,
    pub name: String,
    /// `webview` views have a webview; others (tree views) are shown as a message for now.
    pub webview: bool,
    pub when: String,
}

#[derive(Debug, Clone)]
pub struct ContributedCommand {
    pub id: String,
    pub title: String,
    pub category: String,
    pub extension_id: String,
    /// The `when` of each `menus.commandPalette` entry for this command; none means always listed.
    pub palette_when: Vec<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ContributedKeybinding {
    pub command: String,
    /// VS Code key text for this platform ("ctrl+k ctrl+x").
    pub key: String,
    pub when: String,
    pub args: Option<Value>,
}

#[derive(Debug, Clone, Default)]
pub struct Contributions {
    pub containers: Vec<ViewContainer>,
    pub commands: Vec<ContributedCommand>,
    pub keybindings: Vec<ContributedKeybinding>,
}

fn text(value: &Value, key: &str) -> String {
    value.get(key).and_then(Value::as_str).unwrap_or_default().to_owned()
}

/// A title is a string, or `{ value, original }` when it is localised.
fn title_text(value: &Value, key: &str) -> String {
    let field = &value[key];
    field.as_str().or(field["value"].as_str()).unwrap_or_default().to_owned()
}

fn palette_when(contributes: &Value, command: &str) -> Vec<String> {
    let entries = contributes["menus"]["commandPalette"].as_array().into_iter().flatten();
    entries.filter(|entry| entry["command"] == command).map(|entry| text(entry, "when")).collect()
}

/// `contributes.keybindings` is a list, or a single entry.
fn keybinding_entries(contributes: &Value) -> Vec<&Value> {
    match &contributes["keybindings"] {
        Value::Array(entries) => entries.iter().collect(),
        entry @ Value::Object(_) => vec![entry],
        _ => Vec::new(),
    }
}

/// The platform's own key field when given, else `key`.
fn platform_key(entry: &Value) -> String {
    let platform = if cfg!(target_os = "windows") { "win" } else if cfg!(target_os = "macos") { "mac" } else { "linux" };
    let own = text(entry, platform);
    if own.is_empty() { text(entry, "key") } else { own }
}

fn keybinding(entry: &Value) -> Option<ContributedKeybinding> {
    let (command, key) = (text(entry, "command"), platform_key(entry));
    if command.is_empty() || command.starts_with('-') || key.is_empty() {
        return None;
    }
    Some(ContributedKeybinding { command, key, when: text(entry, "when"), args: entry.get("args").cloned() })
}

fn inside(folder: &Path, relative: &str) -> Option<PathBuf> {
    if relative.is_empty() || relative.contains("..") {
        return None;
    }
    let path = folder.join(relative.trim_start_matches("./"));
    path.is_file().then_some(path)
}

/// The containers, views and commands of every extension, in extension order.
pub fn read(extensions: &[ScannedExtension]) -> Contributions {
    let mut contributions = Contributions::default();
    for extension in extensions {
        let contributes = &extension.description["contributes"];
        for location in ["activitybar", "secondarySidebar", "panel"] {
            for container in contributes["viewsContainers"][location].as_array().into_iter().flatten() {
                let id = text(container, "id");
                if id.is_empty() {
                    continue;
                }
                let views = contributes["views"][&id]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .map(|view| ContributedView { id: text(view, "id"), name: text(view, "name"), webview: text(view, "type") == "webview", when: text(view, "when") })
                    .filter(|view| !view.id.is_empty())
                    .collect();
                contributions.containers.push(ViewContainer {
                    title: text(container, "title"),
                    icon: container.get("icon").and_then(Value::as_str).and_then(|icon| inside(&extension.location, icon)),
                    when: text(container, "when"),
                    extension_id: extension.id.clone(),
                    views,
                    id,
                });
            }
        }
        for command in contributes["commands"].as_array().into_iter().flatten() {
            let id = text(command, "command");
            if id.is_empty() {
                continue;
            }
            let palette_when = palette_when(contributes, &id);
            contributions.commands.push(ContributedCommand { title: title_text(command, "title"), category: title_text(command, "category"), extension_id: extension.id.clone(), palette_when, id });
        }
        contributions.keybindings.extend(keybinding_entries(contributes).into_iter().filter_map(keybinding));
    }
    contributions
}

impl ContributedCommand {
    /// "Category: Title", as the command palette shows it.
    pub fn label(&self) -> String {
        if self.category.is_empty() { self.title.clone() } else { format!("{}: {}", self.category, self.title) }
    }

    /// Whether the command palette lists it with these context keys.
    pub fn in_palette(&self, context: &HashMap<String, Value>) -> bool {
        self.palette_when.is_empty() || self.palette_when.iter().any(|clause| when::holds(clause, context))
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;
    use serde_json::json;

    #[test]
    fn containers_views_and_commands() {
        let description = json!({ "contributes": {
            "viewsContainers": { "activitybar": [{ "id": "c1", "title": "Claude Code", "icon": "missing.svg", "when": "x" }], "secondarySidebar": [{ "id": "c2", "title": "Claude" }] },
            "views": { "c1": [{ "type": "webview", "id": "v1", "name": "Chat" }], "c2": [{ "id": "v2", "name": "Tree" }] },
            "commands": [{ "command": "claude.open", "title": "Open", "category": "Claude Code" }]
        }});
        let extension = ScannedExtension { id: "anthropic.claude-code".into(), location: PathBuf::from("."), description: Arc::new(description) };
        let read = read(&[extension]);
        assert_eq!(read.containers.len(), 2);
        assert_eq!(read.containers[0].views[0].id, "v1");
        assert!(read.containers[0].views[0].webview);
        assert!(!read.containers[1].views[0].webview);
        assert_eq!(read.containers[0].when, "x");
        assert_eq!(read.commands[0].label(), "Claude Code: Open");
    }

    fn read_one(contributes: Value) -> Contributions {
        let description = json!({ "contributes": contributes });
        read(&[ScannedExtension { id: "a.b".into(), location: PathBuf::from("."), description: Arc::new(description) }])
    }

    #[test]
    fn palette_hides_commands_whose_when_fails() {
        let read = read_one(json!({
            "commands": [{ "command": "plain", "title": "Plain" }, { "command": "never", "title": "Never" }, { "command": "keyed", "title": { "value": "Keyed" } }],
            "menus": { "commandPalette": [{ "command": "never", "when": "false" }, { "command": "keyed", "when": "on" }] }
        }));
        let listed = |context: &HashMap<String, Value>| read.commands.iter().filter(|command| command.in_palette(context)).map(|command| command.label()).collect::<Vec<_>>();
        assert_eq!(listed(&HashMap::new()), ["Plain"]);
        assert_eq!(listed(&HashMap::from([("on".to_string(), json!(true))])), ["Plain", "Keyed"]);
    }

    #[test]
    fn keybindings_are_read_and_removals_skipped() {
        let read = read_one(json!({ "keybindings": [
            { "command": "a.run", "key": "ctrl+k ctrl+x", "when": "on", "args": 1 },
            { "command": "-a.other", "key": "ctrl+e" },
            { "command": "a.nokey" }
        ]}));
        assert_eq!(read.keybindings, [ContributedKeybinding { command: "a.run".into(), key: "ctrl+k ctrl+x".into(), when: "on".into(), args: Some(json!(1)) }]);
    }
}
