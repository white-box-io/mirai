//! `@fn:name` (also `@sym:name`) mentions in the composer: symbol suggestions from the project outline,
//! and on send the source of each mentioned symbol as a code block with `path:line`.

use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use context::repo_map::RepoMap;
use context::symbol_source::{self, SymbolMatch};

use crate::file_picker::Suggestion;

pub const PREFIX: &str = "fn:";
/// A row that only says the outline is being built; it cannot be picked.
pub const INDEXING_ROW: &str = "Indexing project…";
const PREFIXES: [&str; 2] = ["fn:", "sym:"];
const CACHE_LIFETIME: Duration = Duration::from_secs(60);
const MAX_SHOWN: usize = 8;

static CACHE: Mutex<Option<HashMap<String, (Instant, Arc<RepoMap>)>>> = Mutex::new(None);
static LOADING: Mutex<Vec<String>> = Mutex::new(Vec::new());

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mention {
    pub name: String,
    pub path: Option<String>,
}

/// The part after `fn:` or `sym:` when the `@` query asks for symbols.
pub fn symbol_filter(query: &str) -> Option<&str> {
    PREFIXES.iter().find_map(|prefix| query.get(..prefix.len()).filter(|start| start.eq_ignore_ascii_case(prefix)).map(|_| &query[prefix.len()..]))
}

/// Every `@fn:name` or `@fn:name:path` word of the text, once each, in order.
pub fn mentions_in(text: &str) -> Vec<Mention> {
    let mut found: Vec<Mention> = Vec::new();
    for word in text.split_whitespace() {
        let Some(rest) = PREFIXES.iter().find_map(|prefix| word.strip_prefix('@').and_then(|word| word.strip_prefix(prefix))) else { continue };
        let name: String = rest.chars().take_while(|character| is_name_character(*character)).collect();
        if name.is_empty() {
            continue;
        }
        let path = rest[name.len()..].strip_prefix(':').map(|path| path.trim_end_matches([',', '.', ')', ';'])).filter(|path| !path.is_empty()).map(String::from);
        let mention = Mention { name, path };
        if !found.contains(&mention) {
            found.push(mention);
        }
    }
    found
}

fn is_name_character(character: char) -> bool {
    character.is_alphanumeric() || character == '_' || character == '$'
}

pub fn suggestions(map: &RepoMap, filter: &str) -> Vec<Suggestion> {
    let found = symbol_source::find(map, filter, MAX_SHOWN * 4);
    let mut shown: Vec<Suggestion> = Vec::new();
    for symbol_match in found {
        let token = if has_twin(map, &symbol_match) { format!("{PREFIX}{}:{}", symbol_match.symbol.name, symbol_match.path) } else { format!("{PREFIX}{}", symbol_match.symbol.name) };
        if shown.iter().all(|suggestion| suggestion.path != token) {
            shown.push(Suggestion { path: token, is_folder: false });
        }
        if shown.len() == MAX_SHOWN {
            break;
        }
    }
    shown
}

/// The same symbol name lives in another file too, so the mention needs the path.
fn has_twin(map: &RepoMap, symbol_match: &SymbolMatch) -> bool {
    map.files().iter().any(|(path, entry)| *path != symbol_match.path && entry.symbols.iter().any(|symbol| symbol.name == symbol_match.symbol.name))
}

/// The kept outline and whether it is old enough to scan again (it stays usable meanwhile).
pub fn cached_map(folder: &str) -> Option<(Arc<RepoMap>, bool)> {
    let cache = CACHE.lock().ok()?;
    let (loaded_at, map) = cache.as_ref()?.get(folder)?;
    Some((map.clone(), loaded_at.elapsed() >= CACHE_LIFETIME))
}

pub fn start_loading(folder: &str) -> bool {
    let Ok(mut loading) = LOADING.lock() else { return false };
    if loading.iter().any(|loading_folder| loading_folder == folder) {
        return false;
    }
    loading.push(folder.to_string());
    true
}

/// Scans (or loads the cached outline of) the project, keeps it, and frees the "scan running" mark. Blocking.
pub fn load_map(folder: &str) -> Arc<RepoMap> {
    let map = scan_map(folder);
    if let Ok(mut loading) = LOADING.lock() {
        loading.retain(|loading_folder| loading_folder != folder);
    }
    map
}

fn scan_map(folder: &str) -> Arc<RepoMap> {
    let map = Arc::new(RepoMap::load_or_scan(Path::new(folder)));
    if let Ok(mut cache) = CACHE.lock() {
        cache.get_or_insert_with(HashMap::new).insert(folder.to_string(), (Instant::now(), map.clone()));
    }
    map
}

/// The prompt with the source of each `@fn:` mention appended. Blocking.
pub fn expand_prompt(prompt: &str, folder: &str) -> String {
    let mentions = mentions_in(prompt);
    if mentions.is_empty() {
        return prompt.to_string();
    }
    let map = scan_map(folder);
    let blocks: Vec<String> = mentions.iter().map(|mention| block_for(&map, mention)).collect();
    format!("{prompt}\n\n{}", blocks.join("\n\n"))
}

fn block_for(map: &RepoMap, mention: &Mention) -> String {
    let Some(found) = find_one(map, mention) else { return format!("(Symbol `{}` was not found in the project outline.)", mention.name) };
    let Ok(text) = std::fs::read_to_string(map.root().join(&found.path)) else { return format!("(Symbol `{}`: could not read {}.)", mention.name, found.path) };
    let symbols = &map.files()[&found.path].symbols;
    let (start, end) = symbol_source::line_range(symbols, found.symbol.line, text.lines().count(), symbol_source::MAX_SOURCE_LINES);
    symbol_source::code_block(&found.path, start, &symbol_source::lines_between(&text, start, end))
}

fn find_one(map: &RepoMap, mention: &Mention) -> Option<SymbolMatch> {
    let wanted_path = mention.path.as_deref().map(|path| path.replace('\\', "/").to_lowercase());
    symbol_source::find(map, &mention.name, usize::MAX)
        .into_iter()
        .filter(|found| found.symbol.name.eq_ignore_ascii_case(&mention.name))
        .find(|found| wanted_path.as_ref().is_none_or(|wanted| found.path.to_lowercase() == *wanted))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn project() -> tempfile::TempDir {
        let folder = tempfile::tempdir().unwrap();
        std::fs::write(folder.path().join("a.js"), "function render(node) {\n  draw(node);\n}\nfunction other() {\n}\n").unwrap();
        std::fs::write(folder.path().join("b.js"), "function render() {\n}\n").unwrap();
        folder
    }

    #[::core::prelude::v1::test]
    fn filter_after_either_prefix() {
        assert_eq!(symbol_filter("fn:ren"), Some("ren"));
        assert_eq!(symbol_filter("SYM:"), Some(""));
        assert_eq!(symbol_filter("table:x"), None);
    }

    #[::core::prelude::v1::test]
    fn mentions_have_name_and_optional_path() {
        let text = "see @fn:render, @sym:save:src/a.rs and @fn:render again, mail me@fn:x";
        assert_eq!(
            mentions_in(text),
            vec![Mention { name: "render".into(), path: None }, Mention { name: "save".into(), path: Some("src/a.rs".into()) }]
        );
    }

    #[::core::prelude::v1::test]
    fn shared_names_get_a_path() {
        let folder = project();
        let map = RepoMap::scan(folder.path());
        let tokens: Vec<String> = suggestions(&map, "render").into_iter().map(|suggestion| suggestion.path).collect();
        assert_eq!(tokens, vec!["fn:render:a.js", "fn:render:b.js"]);
        assert_eq!(suggestions(&map, "other")[0].path, "fn:other");
    }

    #[::core::prelude::v1::test]
    fn block_holds_only_the_symbol_with_path_and_line() {
        let folder = project();
        let map = RepoMap::scan(folder.path());
        let block = block_for(&map, &Mention { name: "render".into(), path: Some("a.js".into()) });
        assert_eq!(block, "a.js:1\n```js\nfunction render(node) {\n  draw(node);\n}\n```");
    }

    #[::core::prelude::v1::test]
    fn unknown_symbol_is_said_plainly() {
        let folder = project();
        let map = RepoMap::scan(folder.path());
        assert!(block_for(&map, &Mention { name: "nope".into(), path: None }).contains("was not found"));
    }
}
