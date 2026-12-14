//! A VS Code language-configuration.json: comments, brackets, auto-closing pairs and indentation rules.

use anyhow::Result;
use serde_json::Value;

use crate::jsonc::parse_jsonc;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct LanguageSettings {
    pub line_comment: Option<String>,
    pub block_comment: Option<(String, String)>,
    pub brackets: Vec<(String, String)>,
    pub auto_closing_pairs: Vec<AutoClosePair>,
    /// Characters before which a pair may be closed automatically.
    pub auto_close_before: Option<String>,
    /// Regex that, matched by a line, indents the next one.
    pub increase_indent: Option<String>,
    /// Regex that, matched by a line, outdents it.
    pub decrease_indent: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct AutoClosePair {
    pub open: String,
    pub close: String,
    pub not_in_string: bool,
    pub not_in_comment: bool,
}

pub fn parse_language_settings(text: &str) -> Result<LanguageSettings> {
    let config = parse_jsonc(text)?;
    let comments = config.get("comments");
    Ok(LanguageSettings {
        line_comment: comments.and_then(|c| c.get("lineComment")).and_then(line_comment),
        block_comment: comments.and_then(|c| c.get("blockComment")).and_then(pair_of_strings),
        brackets: config.get("brackets").and_then(Value::as_array).map(|items| items.iter().filter_map(pair_of_strings).collect()).unwrap_or_default(),
        auto_closing_pairs: config.get("autoClosingPairs").and_then(Value::as_array).map(|items| items.iter().filter_map(auto_close_pair).collect()).unwrap_or_default(),
        auto_close_before: config.get("autoCloseBefore").and_then(Value::as_str).map(str::to_string),
        increase_indent: config.pointer("/indentationRules/increaseIndentPattern").and_then(pattern),
        decrease_indent: config.pointer("/indentationRules/decreaseIndentPattern").and_then(pattern),
    })
}

/// `"//"`, or the newer `{"comment": "//"}` form.
fn line_comment(value: &Value) -> Option<String> {
    value.as_str().or_else(|| value.get("comment")?.as_str()).map(str::to_string)
}

fn pair_of_strings(value: &Value) -> Option<(String, String)> {
    let items = value.as_array()?;
    Some((items.first()?.as_str()?.to_string(), items.get(1)?.as_str()?.to_string()))
}

fn auto_close_pair(value: &Value) -> Option<AutoClosePair> {
    if let Some((open, close)) = pair_of_strings(value) {
        return Some(AutoClosePair { open, close, not_in_string: false, not_in_comment: false });
    }
    let not_in: Vec<&str> = value.get("notIn").and_then(Value::as_array).map(|items| items.iter().filter_map(Value::as_str).collect()).unwrap_or_default();
    Some(AutoClosePair {
        open: value.get("open")?.as_str()?.to_string(),
        close: value.get("close")?.as_str()?.to_string(),
        not_in_string: not_in.contains(&"string"),
        not_in_comment: not_in.contains(&"comment"),
    })
}

/// A pattern is a string, or `{"pattern": "...", "flags": "..."}`.
fn pattern(value: &Value) -> Option<String> {
    value.as_str().or_else(|| value.get("pattern")?.as_str()).map(str::to_string)
}

#[cfg(test)]
mod tests {
    use super::*;

    const PYTHON: &str = r##"{
        "comments": { "lineComment": "#", "blockComment": ["\"\"\"", "\"\"\""] },
        "brackets": [["{", "}"], ["[", "]"], ["(", ")"]],
        "autoClosingPairs": [
            ["{", "}"],
            { "open": "\"", "close": "\"", "notIn": ["string"] },
            { "open": "'", "close": "'", "notIn": ["string", "comment"] },
        ],
        "autoCloseBefore": ";:.,=}])> \n\t",
        // VS Code's own config has comments like this one.
        "indentationRules": {
            "increaseIndentPattern": "^\\s*(?:def|class|if|for|while).*:\\s*$",
            "decreaseIndentPattern": { "pattern": "^\\s*(?:else|elif)\\b.*:\\s*$" }
        }
    }"##;

    #[test]
    fn reads_a_python_like_config() {
        let settings = parse_language_settings(PYTHON).unwrap();
        assert_eq!(settings.line_comment.as_deref(), Some("#"));
        assert_eq!(settings.block_comment, Some(("\"\"\"".to_string(), "\"\"\"".to_string())));
        assert_eq!(settings.brackets.len(), 3);
        assert_eq!(settings.auto_closing_pairs.len(), 3);
        assert!(!settings.auto_closing_pairs[0].not_in_string);
        assert!(settings.auto_closing_pairs[1].not_in_string && !settings.auto_closing_pairs[1].not_in_comment);
        assert!(settings.auto_closing_pairs[2].not_in_comment);
        assert!(settings.increase_indent.as_deref().unwrap().starts_with("^\\s*(?:def"));
        assert!(settings.decrease_indent.as_deref().unwrap().contains("elif"));
    }

    #[test]
    fn empty_config_is_fine() {
        assert_eq!(parse_language_settings("{}").unwrap(), LanguageSettings::default());
        assert_eq!(parse_language_settings(r#"{"comments": {"lineComment": {"comment": "--"}}}"#).unwrap().line_comment.as_deref(), Some("--"));
    }
}
