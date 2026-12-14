use anyhow::{Context, Result};
use serde::Deserialize;
use std::collections::BTreeMap;
use std::path::Path;

/// The parts of a Zed `extension.toml` that Mirai reads.
#[derive(Debug, Clone, Default, Deserialize, PartialEq)]
pub struct Manifest {
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub version: String,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub themes: Vec<String>,
    #[serde(default)]
    pub icon_themes: Vec<String>,
    #[serde(default)]
    pub languages: Vec<String>,
    #[serde(default)]
    pub grammars: BTreeMap<String, toml::Value>,
    #[serde(default)]
    pub language_servers: BTreeMap<String, toml::Value>,
    #[serde(default)]
    pub snippets: Option<toml::Value>,
}

pub fn parse_manifest(text: &str) -> Result<Manifest> {
    toml::from_str(text).context("extension.toml is not valid")
}

pub fn read_manifest(folder: &Path) -> Result<Manifest> {
    let text = std::fs::read_to_string(folder.join("extension.toml")).context("no extension.toml")?;
    parse_manifest(&text)
}

impl Manifest {
    /// Same words as the registry's `provides` list.
    pub fn provides(&self) -> Vec<String> {
        let mut kinds = Vec::new();
        let mut add_if = |present: bool, kind: &str| {
            if present {
                kinds.push(kind.to_string());
            }
        };
        add_if(!self.themes.is_empty(), "themes");
        add_if(!self.icon_themes.is_empty(), "icon-themes");
        add_if(!self.languages.is_empty() || !self.grammars.is_empty(), "languages");
        add_if(!self.language_servers.is_empty(), "language-servers");
        add_if(self.snippets.is_some(), "snippets");
        kinds
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r#"
id = "sample"
name = "Sample"
version = "1.2.3"
description = "A sample"
schema_version = 1
themes = ["themes/sample.json"]
icon_themes = ["icon_themes/sample.json"]
snippets = "snippets.json"

[grammars.sample]
repository = "https://example.com/x"
commit = "abc"

[language_servers.sample-ls]
name = "Sample LS"
languages = ["Sample"]
"#;

    #[::core::prelude::v1::test]
    fn parses_manifest() {
        let manifest = parse_manifest(SAMPLE).expect("parse");
        assert_eq!(manifest.id, "sample");
        assert_eq!(manifest.version, "1.2.3");
        assert_eq!(manifest.themes, vec!["themes/sample.json".to_string()]);
        assert_eq!(manifest.grammars.len(), 1);
        assert_eq!(manifest.language_servers.len(), 1);
        assert_eq!(manifest.provides(), vec!["themes", "icon-themes", "languages", "language-servers", "snippets"]);
    }

    #[::core::prelude::v1::test]
    fn rejects_manifest_without_id() {
        assert!(parse_manifest("name = \"x\"").is_err());
    }
}
