//! Snippets read from disk in Zed and VS Code format, offered in the completion list.

use lsp_types::{CompletionItem, CompletionItemKind, InsertTextFormat};
use serde_json::Value;
use std::collections::HashMap;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex};

/// Most snippet items offered for one completion.
const MAX_SNIPPET_ITEMS: usize = 20;

#[derive(Debug, Clone)]
pub(crate) struct Snippet {
    prefix: String,
    body: String,
    description: Option<String>,
}

static CACHE: LazyLock<Mutex<HashMap<String, Arc<Vec<Snippet>>>>> = LazyLock::new(|| Mutex::new(HashMap::new()));

pub(crate) fn snippets_for_language(language: &str) -> Arc<Vec<Snippet>> {
    if let Some(cached) = cached_snippets(language) {
        return cached;
    }
    let loaded = Arc::new(load_all_files(language));
    store_snippets(language, loaded.clone());
    loaded
}

fn cached_snippets(language: &str) -> Option<Arc<Vec<Snippet>>> {
    let cache = CACHE.lock().ok()?;
    cache.get(language).cloned()
}

fn store_snippets(language: &str, snippets: Arc<Vec<Snippet>>) {
    if let Ok(mut cache) = CACHE.lock() {
        cache.insert(language.to_string(), snippets);
    }
}

fn load_all_files(language: &str) -> Vec<Snippet> {
    let Some(mirai_dir) = mirai_dir() else { return Vec::new() };
    let mut files = language_and_shared_files(&mirai_dir.join("snippets"), language);
    files.extend(extension_snippet_files(&mirai_dir.join("extensions"), language));
    let mut snippets: Vec<Snippet> = files.iter().flat_map(|file| read_snippet_file(file)).collect();
    snippets.extend(vscode_extension_snippets(language));
    snippets
}

/// Snippets that installed VS Code extensions declare for this language. Their files may use
/// block comments and trailing commas, so they are cleaned up before parsing.
fn vscode_extension_snippets(language: &str) -> Vec<Snippet> {
    let files = vscode_ext::installed_languages().snippet_files(language);
    files
        .into_iter()
        .flat_map(|file| {
            let Ok(text) = fs::read_to_string(file) else { return Vec::new() };
            parse_snippet_file(&vscode_ext::jsonc::strip_jsonc(&text)).unwrap_or_else(|error| {
                eprintln!("Skipped VS Code snippets file {}: {error}", file.display());
                Vec::new()
            })
        })
        .collect()
}

fn mirai_dir() -> Option<PathBuf> {
    let home = env::var_os("USERPROFILE").or_else(|| env::var_os("HOME"))?;
    Some(PathBuf::from(home).join(".mirai"))
}

fn language_and_shared_files(snippets_dir: &Path, language: &str) -> Vec<PathBuf> {
    vec![snippets_dir.join(format!("{language}.json")), snippets_dir.join("snippets.json")]
}

fn extension_snippet_files(extensions_dir: &Path, language: &str) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(extensions_dir) else { return Vec::new() };
    entries.flatten().flat_map(|entry| language_and_shared_files(&entry.path().join("snippets"), language)).collect()
}

fn read_snippet_file(file: &Path) -> Vec<Snippet> {
    let Ok(text) = fs::read_to_string(file) else { return Vec::new() };
    match parse_snippet_file(&text) {
        Ok(snippets) => snippets,
        Err(error) => {
            eprintln!("Skipped snippets file {}: {error}", file.display());
            Vec::new()
        }
    }
}

fn parse_snippet_file(text: &str) -> Result<Vec<Snippet>, serde_json::Error> {
    let value: Value = serde_json::from_str(&strip_line_comments(text))?;
    let Some(entries) = value.as_object() else { return Ok(Vec::new()) };
    Ok(entries.values().flat_map(snippets_from_entry).collect())
}

/// Zed and VS Code allow `//` comment lines; a line whose first characters are `//` is dropped.
fn strip_line_comments(text: &str) -> String {
    text.lines().filter(|line| !line.trim_start().starts_with("//")).collect::<Vec<_>>().join("\n")
}

fn snippets_from_entry(entry: &Value) -> Vec<Snippet> {
    let body = strings_of(entry.get("body")).join("\n");
    let description = entry.get("description").and_then(Value::as_str).map(str::to_string);
    strings_of(entry.get("prefix"))
        .into_iter()
        .map(|prefix| Snippet { prefix, body: body.clone(), description: description.clone() })
        .collect()
}

/// A JSON string, or an array of strings, as a list.
fn strings_of(value: Option<&Value>) -> Vec<String> {
    match value {
        Some(Value::String(text)) => vec![text.clone()],
        Some(Value::Array(items)) => items.iter().filter_map(|item| item.as_str().map(str::to_string)).collect(),
        _ => Vec::new(),
    }
}

/// Snippets whose prefix starts with the typed word.
pub(crate) fn matching_snippets<'a>(snippets: &'a [Snippet], word: &str) -> Vec<&'a Snippet> {
    snippets.iter().filter(|snippet| snippet.prefix.starts_with(word)).collect()
}

/// Snippet completion items for the word before the cursor; empty when no word is typed.
pub(crate) fn snippet_completion_items(path: &Path, text: &str, offset: usize) -> Vec<CompletionItem> {
    let word = word_before_cursor(text, offset);
    if word.is_empty() {
        return Vec::new();
    }
    let snippets = snippets_for_language(crate::language::name_for(path));
    matching_snippets(&snippets, word).into_iter().take(MAX_SNIPPET_ITEMS).map(snippet_item).collect()
}

fn snippet_item(snippet: &Snippet) -> CompletionItem {
    CompletionItem {
        label: snippet.prefix.clone(),
        kind: Some(CompletionItemKind::SNIPPET),
        detail: snippet.description.clone(),
        insert_text: Some(snippet.body.clone()),
        insert_text_format: Some(InsertTextFormat::SNIPPET),
        ..Default::default()
    }
}

fn word_before_cursor(text: &str, offset: usize) -> &str {
    let before = &text[..text.floor_char_boundary(offset)];
    let start = before.char_indices().rev().take_while(|(_, character)| is_word_char(*character)).last().map_or(before.len(), |(index, _)| index);
    &before[start..]
}

fn is_word_char(character: char) -> bool {
    character.is_alphanumeric() || character == '_'
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn parses_a_string_prefix_and_a_string_body() {
        let text = r#"{ "Function": { "prefix": "fn", "body": "fn $1() {}", "description": "Function" } }"#;
        let snippets = parse_snippet_file(text).expect("valid json");
        assert_eq!(snippets.len(), 1);
        assert_eq!(snippets[0].prefix, "fn");
        assert_eq!(snippets[0].body, "fn $1() {}");
        assert_eq!(snippets[0].description.as_deref(), Some("Function"));
    }

    #[::core::prelude::v1::test]
    fn array_prefix_gives_one_snippet_per_prefix_and_array_body_joins_lines() {
        let text = "{\n// a comment line\n\"Log\": { \"prefix\": [\"log\", \"logm\"], \"body\": [\"console.log($1);\", \"// kept in body\"] } }";
        let snippets = parse_snippet_file(text).expect("valid json");
        let prefixes: Vec<&str> = snippets.iter().map(|snippet| snippet.prefix.as_str()).collect();
        assert_eq!(prefixes, ["log", "logm"]);
        assert_eq!(snippets[1].body, "console.log($1);\n// kept in body");
        assert_eq!(snippets[0].description, None);
    }

    #[::core::prelude::v1::test]
    fn matching_keeps_only_prefixes_that_start_with_the_word() {
        let text = r#"{ "A": { "prefix": "log", "body": "x" }, "B": { "prefix": "fn", "body": "y" } }"#;
        let snippets = parse_snippet_file(text).expect("valid json");
        let matched: Vec<&str> = matching_snippets(&snippets, "lo").into_iter().map(|snippet| snippet.prefix.as_str()).collect();
        assert_eq!(matched, ["log"]);
        assert!(matching_snippets(&snippets, "zz").is_empty());
    }

    #[::core::prelude::v1::test]
    fn word_before_cursor_is_the_word_ending_at_the_cursor() {
        assert_eq!(word_before_cursor("let x = fo", 10), "fo");
        assert_eq!(word_before_cursor("let x = ", 8), "");
    }
}
