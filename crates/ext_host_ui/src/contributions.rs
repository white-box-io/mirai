//! What extensions declare in package.json that Mirai shows: view containers (an activity bar icon each), their
//! views, and commands with titles (for the command list and view title buttons).

use std::path::{Path, PathBuf};

use serde_json::Value;
use vscode_exthost::scan::ScannedExtension;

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
}

#[derive(Debug, Clone, Default)]
pub struct Contributions {
    pub containers: Vec<ViewContainer>,
    pub commands: Vec<ContributedCommand>,
}

fn text(value: &Value, key: &str) -> String {
    value.get(key).and_then(Value::as_str).unwrap_or_default().to_owned()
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
            contributions.commands.push(ContributedCommand { title: text(command, "title"), category: text(command, "category"), extension_id: extension.id.clone(), id });
        }
    }
    contributions
}

impl ContributedCommand {
    /// "Category: Title", as the command palette shows it.
    pub fn label(&self) -> String {
        if self.category.is_empty() { self.title.clone() } else { format!("{}: {}", self.category, self.title) }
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
}
