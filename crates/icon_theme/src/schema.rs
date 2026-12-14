use std::collections::HashMap;

use serde::Deserialize;

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct IconThemeFamily {
    pub name: String,
    pub author: String,
    pub themes: Vec<IconThemeEntry>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct IconThemeEntry {
    pub name: String,
    pub appearance: String,
    pub directory_icons: CollapsedExpandedIcons,
    pub named_directory_icons: HashMap<String, CollapsedExpandedIcons>,
    pub chevron_icons: CollapsedExpandedIcons,
    pub file_stems: HashMap<String, String>,
    pub file_suffixes: HashMap<String, String>,
    pub file_icons: HashMap<String, IconDefinition>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct CollapsedExpandedIcons {
    pub collapsed: Option<String>,
    pub expanded: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct IconDefinition {
    pub path: String,
}
