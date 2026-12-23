//! Completion in .sql files: SQL keywords, the project database's table names, and column names (only the
//! columns of `table.` or `alias.` after a dot). The window registers how a file's schema is read (the project's
//! linked MySQL connection), so this crate needs no database code; the schema is kept for a few minutes.

use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use gpui_component::input::{CompletionProvider, EditorState, Rope};
use gpui_kit::*;
use lsp_types::{CompletionContext, CompletionItem, CompletionItemKind, CompletionResponse};

use crate::suggestions;

/// Tables with their columns, in the database's order.
pub type SqlSchema = Vec<(String, Vec<String>)>;
/// Reads the schema of the database linked to the project holding a file. Blocking; runs on a background thread.
pub type SqlSchemaLoader = fn(&Path) -> Option<SqlSchema>;

static LOADER: OnceLock<SqlSchemaLoader> = OnceLock::new();
const SCHEMA_LIFETIME: Duration = Duration::from_secs(300);

pub fn set_sql_schema_loader(loader: SqlSchemaLoader) {
    let _ = LOADER.set(loader);
}

const KEYWORDS: &[&str] = &[
    "SELECT", "FROM", "WHERE", "AND", "OR", "NOT", "NULL", "IS", "IN", "LIKE", "BETWEEN", "EXISTS", "AS", "DISTINCT", "INSERT", "INTO", "VALUES", "UPDATE", "SET", "DELETE",
    "JOIN", "INNER", "LEFT", "RIGHT", "OUTER", "CROSS", "ON", "USING", "GROUP", "BY", "ORDER", "ASC", "DESC", "HAVING", "LIMIT", "OFFSET", "UNION", "ALL", "CASE", "WHEN",
    "THEN", "ELSE", "END", "CREATE", "TABLE", "ALTER", "DROP", "ADD", "COLUMN", "INDEX", "PRIMARY", "KEY", "FOREIGN", "REFERENCES", "UNIQUE", "DEFAULT", "AUTO_INCREMENT",
    "CONSTRAINT", "VIEW", "TRUNCATE", "DATABASE", "SHOW", "DESCRIBE", "EXPLAIN", "COUNT", "SUM", "AVG", "MIN", "MAX", "NOW", "CONCAT", "COALESCE", "IFNULL", "DATE_FORMAT",
    "GROUP_CONCAT", "INT", "VARCHAR", "TEXT", "DATETIME", "TIMESTAMP", "DECIMAL", "BOOLEAN", "ENGINE", "CHARSET", "COLLATE", "IF", "REPLACE", "DUPLICATE", "TRANSACTION",
    "COMMIT", "ROLLBACK",
];

fn is_name_char(character: char) -> bool {
    character.is_ascii_alphanumeric() || character == '_' || character == '$'
}

/// The name before the dot when the caret is right after `name.` plus an optional partly typed word.
fn qualifier_before(text: &str, offset: usize) -> Option<&str> {
    let before = &text[..text.floor_char_boundary(offset)];
    let word_start = before.trim_end_matches(is_name_char).len();
    let before_word = &before[..word_start];
    let before_dot = before_word.strip_suffix('.')?.trim_end_matches('`');
    let name_start = before_dot.trim_end_matches(is_name_char).len();
    let name = &before_dot[name_start..];
    (!name.is_empty()).then_some(name)
}

/// Tables the statement names after FROM, JOIN, UPDATE or INTO, each with its alias when it has one.
pub(crate) fn referenced_tables(statement: &str) -> Vec<(String, Option<String>)> {
    static PATTERN: OnceLock<regex::Regex> = OnceLock::new();
    let pattern = PATTERN.get_or_init(|| regex::Regex::new(r"(?i)\b(?:from|join|update|into)\s+`?([A-Za-z0-9_$]+)`?(?:\s+(?:as\s+)?`?([A-Za-z0-9_$]+)`?)?").expect("valid pattern"));
    pattern
        .captures_iter(statement)
        .map(|captures| {
            let alias = captures.get(2).map(|alias| alias.as_str().to_string()).filter(|alias| !KEYWORDS.iter().any(|keyword| keyword.eq_ignore_ascii_case(alias)));
            (captures[1].to_string(), alias)
        })
        .collect()
}

/// The statement around the caret, for its table names and aliases.
fn statement_around(text: &str, offset: usize) -> &str {
    crate::sql_run::statement_ranges(text).into_iter().find(|range| range.start <= offset && offset <= range.end + 1).map_or(text, |range| &text[range])
}

/// The suggestions for the caret, before ranking by the typed word.
pub(crate) fn items_for(text: &str, offset: usize, schema: &SqlSchema) -> Vec<CompletionItem> {
    let statement = statement_around(text, offset);
    let referenced = referenced_tables(statement);
    let columns_of = |table: &str| schema.iter().find(|(name, _)| name.eq_ignore_ascii_case(table)).map(|(name, columns)| (name.clone(), columns.clone()));
    let column_item = |column: &str, table: &str| CompletionItem { label: column.to_string(), kind: Some(CompletionItemKind::FIELD), detail: Some(table.to_string()), ..Default::default() };
    if let Some(qualifier) = qualifier_before(text, offset) {
        let table = referenced.iter().find(|(_, alias)| alias.as_deref().is_some_and(|alias| alias.eq_ignore_ascii_case(qualifier))).map_or(qualifier, |(table, _)| table.as_str());
        return columns_of(table).map(|(name, columns)| columns.iter().map(|column| column_item(column, &name)).collect()).unwrap_or_default();
    }
    let mut items: Vec<CompletionItem> = Vec::new();
    for (table, _) in &referenced {
        if let Some((name, columns)) = columns_of(table) {
            items.extend(columns.iter().map(|column| column_item(column, &name)));
        }
    }
    items.extend(schema.iter().map(|(table, _)| CompletionItem { label: table.clone(), kind: Some(CompletionItemKind::STRUCT), detail: Some("table".to_string()), ..Default::default() }));
    items.extend(KEYWORDS.iter().map(|keyword| CompletionItem { label: keyword.to_string(), kind: Some(CompletionItemKind::KEYWORD), ..Default::default() }));
    for word in suggestions::words_from_file(text, offset) {
        if !items.iter().any(|item| item.label.eq_ignore_ascii_case(&word.label)) {
            items.push(word);
        }
    }
    let mut seen = std::collections::HashSet::new();
    items.retain(|item| seen.insert(item.label.clone()));
    items
}

struct SqlProvider {
    path: PathBuf,
    inner: Option<Rc<dyn CompletionProvider>>,
    schema: Arc<Mutex<Option<(Instant, Arc<SqlSchema>)>>>,
}

/// The cached schema, or a fresh read when the cache is old. Blocking.
fn schema_for(path: &Path, cache: &Mutex<Option<(Instant, Arc<SqlSchema>)>>) -> Arc<SqlSchema> {
    if let Ok(cached) = cache.lock()
        && let Some((loaded_at, schema)) = cached.as_ref()
        && loaded_at.elapsed() < SCHEMA_LIFETIME
    {
        return schema.clone();
    }
    let loaded = Arc::new(LOADER.get().and_then(|loader| loader(path)).unwrap_or_default());
    if let Ok(mut cached) = cache.lock() {
        *cached = Some((Instant::now(), loaded.clone()));
    }
    loaded
}

impl CompletionProvider for SqlProvider {
    fn completions(&self, text: &Rope, offset: usize, trigger: CompletionContext, window: &mut Window, cx: &mut App) -> Task<anyhow::Result<CompletionResponse>> {
        let inner = self.inner.as_ref().map(|inner| inner.completions(text, offset, trigger, window, cx));
        let (path, cache, text) = (self.path.clone(), self.schema.clone(), text.to_string());
        cx.background_spawn(async move {
            let schema = schema_for(&path, &cache);
            let mut items = suggestions::rank(items_for(&text, offset, &schema), &text, offset);
            if let Some(inner) = inner {
                let more = match inner.await {
                    Ok(CompletionResponse::Array(items)) => items,
                    Ok(CompletionResponse::List(list)) => list.items,
                    Err(_) => Vec::new(),
                };
                items.extend(more.into_iter().filter(|item| item.kind != Some(CompletionItemKind::TEXT)));
            }
            Ok(CompletionResponse::Array(items))
        })
    }

    fn is_completion_trigger(&self, offset: usize, new_text: &str, cx: &mut App) -> bool {
        self.inner.as_ref().is_some_and(|inner| inner.is_completion_trigger(offset, new_text, cx)) || new_text.chars().last().is_some_and(|last| is_name_char(last) || last == '.')
    }
}

/// Puts SQL completion on a .sql file's editor, in front of whatever completion it already has.
pub(crate) fn install(editor: &Entity<EditorState>, path: &Path, cx: &mut App) {
    if !crate::sql_run::is_sql_path(path) {
        return;
    }
    let path = path.to_path_buf();
    editor.update(cx, |state, cx| {
        let lsp = state.lsp_mut();
        let inner = lsp.completion_provider.take();
        lsp.completion_provider = Some(Rc::new(SqlProvider { path, inner, schema: Arc::new(Mutex::new(None)) }));
        lsp.set_completion_highlighter(Rc::new(suggestions::highlight));
        state.refresh(cx);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn schema() -> SqlSchema {
        vec![("users".into(), vec!["id".into(), "email".into()]), ("orders".into(), vec!["id".into(), "user_id".into(), "total".into()])]
    }

    #[::core::prelude::v1::test]
    fn after_an_alias_dot_only_that_tables_columns_show() {
        let text = "SELECT o. FROM orders o JOIN users u ON u.id = o.user_id";
        let labels: Vec<String> = items_for(text, 9, &schema()).into_iter().map(|item| item.label).collect();
        assert_eq!(labels, vec!["id", "user_id", "total"]);
        let text = "SELECT users.em";
        let labels: Vec<String> = items_for(text, text.len(), &schema()).into_iter().map(|item| item.label).collect();
        assert_eq!(labels, vec!["id", "email"]);
    }

    #[::core::prelude::v1::test]
    fn plain_words_get_tables_keywords_and_named_tables_columns() {
        let text = "SELECT  FROM users WHERE ";
        let items = items_for(text, 7, &schema());
        assert_eq!(items[0].label, "id");
        assert!(items.iter().any(|item| item.label == "orders" && item.kind == Some(CompletionItemKind::STRUCT)));
        assert!(items.iter().any(|item| item.label == "SELECT"));
        assert!(!items.iter().any(|item| item.label == "total"));
        assert_eq!(referenced_tables("UPDATE `users` SET a = 1"), vec![("users".to_string(), None)]);
        assert_eq!(referenced_tables("FROM orders AS o WHERE"), vec![("orders".to_string(), Some("o".to_string()))]);
    }
}
