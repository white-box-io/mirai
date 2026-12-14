//! Parse a Zed `languages/<lang>/config.toml`.

use anyhow::{Context, Result};
use serde::Deserialize;

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct BracketPair {
    pub start: String,
    pub end: String,
}

#[derive(Debug, Clone, Deserialize)]
struct RawLanguageConfig {
    name: String,
    grammar: Option<String>,
    #[serde(default)]
    path_suffixes: Vec<String>,
    #[serde(default)]
    line_comments: Vec<String>,
    block_comment: Option<toml::Value>,
    #[serde(default)]
    brackets: Vec<BracketPair>,
    tab_size: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExtensionLanguageConfig {
    pub name: String,
    pub grammar: String,
    pub path_suffixes: Vec<String>,
    pub line_comments: Vec<String>,
    pub block_comment: Option<(String, String)>,
    pub brackets: Vec<BracketPair>,
    pub tab_size: Option<u32>,
}

pub fn parse_language_config(source: &str) -> Result<ExtensionLanguageConfig> {
    let raw: RawLanguageConfig = toml::from_str(source).context("invalid language config")?;
    let grammar = raw.grammar.context("language config has no grammar")?;
    Ok(ExtensionLanguageConfig {
        name: raw.name,
        grammar,
        path_suffixes: raw.path_suffixes,
        line_comments: raw.line_comments,
        block_comment: raw.block_comment.as_ref().and_then(block_comment_pair),
        brackets: raw.brackets,
        tab_size: raw.tab_size,
    })
}

fn block_comment_pair(value: &toml::Value) -> Option<(String, String)> {
    let parts = value.as_array()?;
    let start = parts.first()?.as_str()?;
    let end = parts.get(1)?.as_str()?;
    Some((start.to_string(), end.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    const ZIG_CONFIG: &str = r#"
name = "Zig"
grammar = "zig"
path_suffixes = ["zig", "zon"]
line_comments = ["// ", "/// "]
block_comment = ["/* ", " */"]
tab_size = 4
brackets = [
    { start = "{", end = "}", close = true, newline = true },
    { start = "(", end = ")", close = true, newline = false },
]
"#;

    #[::core::prelude::v1::test]
    fn parses_zig_style_config() {
        let config = parse_language_config(ZIG_CONFIG).unwrap();
        assert_eq!(config.name, "Zig");
        assert_eq!(config.grammar, "zig");
        assert_eq!(config.path_suffixes, vec!["zig", "zon"]);
        assert_eq!(config.line_comments, vec!["// ", "/// "]);
        assert_eq!(config.block_comment, Some(("/* ".into(), " */".into())));
        assert_eq!(config.brackets.len(), 2);
        assert_eq!(config.tab_size, Some(4));
    }

    #[::core::prelude::v1::test]
    fn rejects_config_without_grammar() {
        assert!(parse_language_config("name = \"Plain\"").is_err());
    }

    #[::core::prelude::v1::test]
    fn minimal_config_uses_defaults() {
        let config = parse_language_config("name = \"A\"\ngrammar = \"a\"").unwrap();
        assert!(config.path_suffixes.is_empty());
        assert!(config.block_comment.is_none());
    }
}
