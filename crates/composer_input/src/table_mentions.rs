//! `@table:name` mentions in the composer: the table list for the `@` picker, and on send
//! the schema, foreign keys and masked sample rows of each mentioned table.

use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use office::mysql::{Grid, MysqlConnection, MysqlKind};

use crate::file_picker::Suggestion;
use crate::schema_to_chat;

pub const PREFIX: &str = "table:";
const CACHE_LIFETIME: Duration = Duration::from_secs(300);
const MAX_SHOWN: usize = 8;
const SAMPLE_ROWS: usize = 5;
const MASKED_WORDS: [&str; 7] = ["password", "token", "secret", "otp", "mobile", "email", "phone"];

static CACHE: Mutex<Option<HashMap<String, (Instant, Vec<String>)>>> = Mutex::new(None);
static LOADING: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// The part after `table:` when the `@` query asks for tables.
pub fn table_filter(query: &str) -> Option<&str> {
    query.get(..PREFIX.len()).filter(|start| start.eq_ignore_ascii_case(PREFIX)).map(|_| &query[PREFIX.len()..])
}

/// Table names in the order of first mention: every `@table:name` word of the text.
pub fn table_names_in(text: &str) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    for word in text.split_whitespace() {
        let Some(rest) = word.strip_prefix("@table:") else { continue };
        let name: String = rest.chars().take_while(|character| is_name_character(*character)).collect();
        if !name.is_empty() && !names.contains(&name) {
            names.push(name);
        }
    }
    names
}

fn is_name_character(character: char) -> bool {
    character.is_ascii_alphanumeric() || character == '_' || character == '$'
}

pub fn table_suggestions(tables: &[String], filter: &str) -> Vec<Suggestion> {
    let filter = filter.to_lowercase();
    tables
        .iter()
        .filter(|table| table.to_lowercase().contains(&filter))
        .take(MAX_SHOWN)
        .map(|table| Suggestion { path: format!("{PREFIX}{table}"), is_folder: false })
        .collect()
}

pub fn is_sensitive_column(name: &str) -> bool {
    let lower = name.to_lowercase();
    MASKED_WORDS.iter().any(|word| lower.contains(word))
}

/// Sensitive columns show `***`; the rest are flattened and cut by the shared cell rules.
pub fn masked_samples(grid: &Grid) -> Grid {
    let sensitive: Vec<bool> = grid.columns.iter().map(|name| is_sensitive_column(name)).collect();
    let rows = grid
        .rows
        .iter()
        .map(|row| row.iter().enumerate().map(|(position, value)| if sensitive.get(position) == Some(&true) { "***".to_string() } else { value.clone() }).collect())
        .collect();
    Grid { columns: grid.columns.clone(), rows, millis: grid.millis }
}

fn cached_tables_for(key: &str) -> Option<Vec<String>> {
    let cache = CACHE.lock().ok()?;
    let (loaded_at, tables) = cache.as_ref()?.get(key)?;
    (loaded_at.elapsed() < CACHE_LIFETIME).then(|| tables.clone())
}

/// The project's table names when loaded less than 5 minutes ago.
pub fn cached_tables(folder: &str) -> Option<Vec<String>> {
    cached_tables_for(folder)
}

/// True when a load for this folder should start now; marks it as running.
pub fn start_loading(folder: &str) -> bool {
    let Ok(mut loading) = LOADING.lock() else { return false };
    if loading.iter().any(|running| running == folder) || cached_tables_for(folder).is_some() {
        return false;
    }
    loading.push(folder.to_string());
    true
}

/// Lists the tables of the project's database. Blocking: run it on a background thread.
pub fn load_tables(folder: &str) -> Vec<String> {
    let tables = list_tables(folder).unwrap_or_default();
    if let Ok(mut cache) = CACHE.lock() {
        cache.get_or_insert_with(HashMap::new).insert(folder.to_string(), (Instant::now(), tables.clone()));
    }
    if let Ok(mut loading) = LOADING.lock() {
        loading.retain(|running| running != folder);
    }
    tables
}

/// Connections to try in order, and the database: a Local copy first, then the assigned one.
fn targets(folder: &str) -> Option<(Vec<MysqlConnection>, String)> {
    let project = office::connection::connection_for(folder).filter(|project| !project.mysql_connection.is_empty() && !project.database.is_empty())?;
    let all = office::mysql::load();
    let assigned = all.iter().find(|connection| connection.id == project.mysql_connection)?.clone();
    let mut order: Vec<MysqlConnection> = Vec::new();
    if assigned.kind != MysqlKind::Local {
        order.extend(all.iter().filter(|connection| connection.kind == MysqlKind::Local && connection.default_database == project.database).cloned());
    }
    order.push(assigned);
    Some((order, project.database))
}

fn list_tables(folder: &str) -> Option<Vec<String>> {
    let (connections, database) = targets(folder)?;
    connections.iter().find_map(|connection| office::mysql::tables(connection, &database).ok())
}

/// The prompt with a schema block appended for each `@table:` mention. Blocking.
pub fn expand_prompt(prompt: &str, folder: &str) -> String {
    let names = table_names_in(prompt);
    if names.is_empty() {
        return prompt.to_string();
    }
    let Some((connections, database)) = targets(folder) else {
        return format!("{prompt}\n\n(Table mentions could not be attached: this project has no database assigned.)");
    };
    let blocks: Vec<String> = names.iter().map(|table| table_block(&connections, &database, table)).collect();
    format!("{prompt}\n\n{}", blocks.join("\n\n"))
}

fn table_block(connections: &[MysqlConnection], database: &str, table: &str) -> String {
    let mut last_error = String::new();
    for connection in connections {
        match read_table(connection, database, table) {
            Ok(block) => return block,
            Err(error) => last_error = format!("{error:#}"),
        }
    }
    format!("Table `{table}` could not be read: {last_error}")
}

fn read_table(connection: &MysqlConnection, database: &str, table: &str) -> anyhow::Result<String> {
    anyhow::ensure!(table.chars().all(is_name_character), "unsafe table name");
    let create = office::mysql::run(connection, database, &format!("SHOW CREATE TABLE `{table}`"))?;
    let statement = schema_to_chat::create_statement_of(&create).ok_or_else(|| anyhow::anyhow!("no CREATE statement returned"))?;
    let samples = office::mysql::run(connection, database, &format!("SELECT * FROM `{table}` LIMIT {SAMPLE_ROWS}"))?;
    let keys = office::mysql::run(connection, "information_schema", &foreign_keys_sql(database, table))?;
    let mut block = schema_to_chat::schema_message(table, &statement, Some(&masked_samples(&samples)));
    if let Some(list) = foreign_key_lines(&keys) {
        block.push_str(&format!("\n\nForeign keys:\n{list}"));
    }
    Ok(block)
}

fn foreign_keys_sql(database: &str, table: &str) -> String {
    format!(
        "SELECT TABLE_NAME, COLUMN_NAME, REFERENCED_TABLE_NAME, REFERENCED_COLUMN_NAME FROM KEY_COLUMN_USAGE WHERE TABLE_SCHEMA = '{database}' AND REFERENCED_TABLE_NAME IS NOT NULL AND (TABLE_NAME = '{table}' OR REFERENCED_TABLE_NAME = '{table}') ORDER BY TABLE_NAME, COLUMN_NAME LIMIT 100"
    )
}

fn foreign_key_lines(grid: &Grid) -> Option<String> {
    let lines: Vec<String> = grid
        .rows
        .iter()
        .filter(|row| row.len() >= 4)
        .map(|row| format!("- `{}`.`{}` -> `{}`.`{}`", row[0], row[1], row[2], row[3]))
        .collect();
    (!lines.is_empty()).then(|| lines.join("\n"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn grid(columns: &[&str], row: &[&str]) -> Grid {
        Grid { columns: columns.iter().map(|name| name.to_string()).collect(), rows: vec![row.iter().map(|value| value.to_string()).collect()], millis: 0 }
    }

    #[::core::prelude::v1::test]
    fn sensitive_columns_are_masked() {
        let masked = masked_samples(&grid(&["id", "user_email", "Password_hash", "api_token", "city"], &["7", "a@b.c", "x", "t", "Pune"]));
        assert_eq!(masked.rows[0], vec!["7", "***", "***", "***", "Pune"]);
    }

    #[::core::prelude::v1::test]
    fn plain_columns_are_not_sensitive() {
        assert!(!is_sensitive_column("name"));
        assert!(is_sensitive_column("mobile_no"));
        assert!(is_sensitive_column("OTP"));
    }

    #[::core::prelude::v1::test]
    fn mentions_are_parsed_once_in_order() {
        let text = "compare @table:users and @table:orders, then @table:users again @file.rs";
        assert_eq!(table_names_in(text), vec!["users", "orders"]);
        assert!(table_names_in("mail me@table:x").is_empty());
    }

    #[::core::prelude::v1::test]
    fn picker_query_after_prefix() {
        assert_eq!(table_filter("table:us"), Some("us"));
        assert_eq!(table_filter("Table:"), Some(""));
        assert_eq!(table_filter("tab"), None);
    }

    #[::core::prelude::v1::test]
    fn suggestions_filter_by_name() {
        let tables = vec!["users".to_string(), "orders".to_string()];
        assert_eq!(table_suggestions(&tables, "ORD")[0].path, "table:orders");
    }
}
