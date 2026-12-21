//! What an extension adds, read from its package.json `contributes`, for the FEATURES tab of the Extensions page
//! (VS Code's "Feature Contributions"): commands, settings, keyboard shortcuts, views, languages and the rest.

use std::path::Path;

use anyhow::{Context, Result};
use serde_json::Value;

use crate::http::get_bytes;

/// One kind of contribution and the items under it.
#[derive(Debug, Clone, PartialEq)]
pub struct FeatureGroup {
    pub title: String,
    /// Each item as a name and a short description (may be empty).
    pub items: Vec<(String, String)>,
}

/// The features of an installed extension, from its folder.
pub fn local_features(folder: &Path) -> Vec<FeatureGroup> {
    std::fs::read(folder.join("package.json")).ok().and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok()).map(|manifest| features(&manifest)).unwrap_or_default()
}

/// The features from a package.json on the marketplace.
pub fn remote_features(url: &str) -> Result<Vec<FeatureGroup>> {
    let manifest: Value = serde_json::from_slice(&get_bytes(url, &[])?).context("the package.json is not JSON")?;
    Ok(features(&manifest))
}

fn text(value: &Value, key: &str) -> String {
    match value.get(key) {
        Some(Value::String(text)) => text.clone(),
        // Some titles are `{ value, original }`.
        Some(Value::Object(object)) => object.get("value").and_then(Value::as_str).unwrap_or_default().to_owned(),
        _ => String::new(),
    }
}

fn list<'a>(contributes: &'a Value, key: &str) -> impl Iterator<Item = &'a Value> {
    contributes.get(key).and_then(Value::as_array).into_iter().flatten()
}

pub fn features(manifest: &Value) -> Vec<FeatureGroup> {
    let contributes = &manifest["contributes"];
    let mut groups = Vec::new();
    let mut push = |title: &str, items: Vec<(String, String)>| {
        if !items.is_empty() {
            groups.push(FeatureGroup { title: title.to_owned(), items });
        }
    };
    push("Commands", list(contributes, "commands").map(|command| (text(command, "title"), text(command, "command"))).collect());
    let settings_blocks: Vec<&Value> = match contributes.get("configuration") {
        Some(Value::Array(blocks)) => blocks.iter().collect(),
        Some(block) => vec![block],
        None => Vec::new(),
    };
    let settings = settings_blocks
        .into_iter()
        .filter_map(|block| block.get("properties").and_then(Value::as_object))
        .flatten()
        .map(|(key, property)| {
            let about = Some(text(property, "markdownDescription")).filter(|about| !about.is_empty()).unwrap_or_else(|| text(property, "description"));
            (key.clone(), about)
        })
        .collect();
    push("Settings", settings);
    push("Keyboard Shortcuts", list(contributes, "keybindings").map(|binding| (Some(text(binding, "win")).filter(|key| !key.is_empty()).unwrap_or_else(|| text(binding, "key")), text(binding, "command"))).collect());
    let containers = contributes.get("viewsContainers").and_then(Value::as_object).into_iter().flatten().flat_map(|(place, containers)| containers.as_array().into_iter().flatten().map(move |container| (text(container, "title"), place.clone())));
    push("View Containers", containers.collect());
    let views = contributes.get("views").and_then(Value::as_object).into_iter().flatten().flat_map(|(place, views)| views.as_array().into_iter().flatten().map(move |view| (text(view, "name"), place.clone())));
    push("Views", views.collect());
    push("Languages", list(contributes, "languages").map(|language| (text(language, "id"), language["extensions"].as_array().into_iter().flatten().filter_map(Value::as_str).collect::<Vec<_>>().join(" "))).collect());
    push("Color Themes", list(contributes, "themes").map(|theme| (text(theme, "label"), text(theme, "uiTheme"))).collect());
    push("File Icon Themes", list(contributes, "iconThemes").map(|theme| (text(theme, "label"), text(theme, "id"))).collect());
    push("Snippets", list(contributes, "snippets").map(|snippet| (text(snippet, "language"), text(snippet, "path"))).collect());
    push("Debuggers", list(contributes, "debuggers").map(|debugger| (text(debugger, "label"), text(debugger, "type"))).collect());
    push("Activation Events", manifest["activationEvents"].as_array().into_iter().flatten().filter_map(Value::as_str).map(|event| (event.to_owned(), String::new())).collect());
    groups
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn features_group_the_contributions() {
        let manifest = json!({
            "activationEvents": ["onStartupFinished"],
            "contributes": {
                "commands": [{ "command": "claude-vscode.editor.open", "title": "Open in New Tab" }],
                "configuration": { "properties": { "claudeCode.useTerminal": { "description": "Use the terminal" } } },
                "viewsContainers": { "activitybar": [{ "id": "claude-sidebar", "title": "Claude Code" }] },
                "views": { "claude-sidebar": [{ "id": "claudeVSCodeSidebar", "name": "Claude Code", "type": "webview" }] }
            }
        });
        let groups = features(&manifest);
        let titles: Vec<&str> = groups.iter().map(|group| group.title.as_str()).collect();
        assert_eq!(titles, vec!["Commands", "Settings", "View Containers", "Views", "Activation Events"]);
        assert_eq!(groups[0].items[0], ("Open in New Tab".to_owned(), "claude-vscode.editor.open".to_owned()));
        assert_eq!(groups[1].items[0].0, "claudeCode.useTerminal");
    }
}
