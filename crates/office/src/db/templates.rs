//! Saved query templates for the Database page. Placeholders: {table} {columns} {database} {selection}.

use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DbTemplate {
    pub id: String,
    pub name: String,
    pub sql: String,
    pub key: Option<u8>,
    pub in_table_menu: bool,
}

fn templates_file() -> std::path::PathBuf {
    paths::mirai_dir().join("db-templates.json")
}

/// Atomic JSON write: temporary file next to the target, then rename.
pub(crate) fn write_json_atomic(path: &Path, value: &impl Serialize) -> Result<()> {
    std::fs::create_dir_all(paths::mirai_dir())?;
    let temporary = path.with_extension("json.tmp");
    std::fs::write(&temporary, serde_json::to_vec_pretty(value)?)?;
    std::fs::rename(temporary, path)?;
    Ok(())
}

fn default_template(id: &str, name: &str, sql: &str, key: u8) -> DbTemplate {
    DbTemplate { id: id.to_string(), name: name.to_string(), sql: sql.to_string(), key: Some(key), in_table_menu: true }
}

pub fn default_templates() -> Vec<DbTemplate> {
    vec![
        default_template("show-create-table", "SHOW CREATE TABLE", "SHOW CREATE TABLE {table};", 1),
        default_template("describe", "DESCRIBE", "DESCRIBE {table};", 2),
        default_template("latest-100", "Latest 100", "SELECT * FROM {table} ORDER BY 1 DESC LIMIT 100;", 3),
        default_template("insert-all-columns", "INSERT all columns", "INSERT INTO {table} ({columns}) VALUES ();", 4),
        default_template("count-rows", "Count rows", "SELECT COUNT(*) FROM {table};", 5),
    ]
}

pub fn load() -> Vec<DbTemplate> {
    match std::fs::read_to_string(templates_file()) {
        Ok(text) => serde_json::from_str(&text).unwrap_or_else(|_| default_templates()),
        Err(_) => default_templates(),
    }
}

pub fn save(templates: &[DbTemplate]) -> Result<()> {
    write_json_atomic(&templates_file(), &templates)
}

fn quote_name(name: &str) -> String {
    format!("`{}`", name.replace('`', "``"))
}

/// Fills the placeholders in one pass, so text inside a value is never expanded again.
pub fn expand(sql: &str, table: &str, columns: &[String], database: &str, selection: &str) -> String {
    let column_list = columns.iter().map(|name| quote_name(name)).collect::<Vec<_>>().join(", ");
    let replacements = [("{table}", quote_name(table)), ("{columns}", column_list), ("{database}", quote_name(database)), ("{selection}", selection.to_string())];
    let mut result = String::with_capacity(sql.len());
    let mut rest = sql;
    'scan: while let Some(character) = rest.chars().next() {
        for (placeholder, value) in &replacements {
            if let Some(after) = rest.strip_prefix(placeholder) {
                result.push_str(value);
                rest = after;
                continue 'scan;
            }
        }
        result.push(character);
        rest = &rest[character.len_utf8()..];
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_have_keys_one_to_five() {
        let templates = default_templates();
        assert_eq!(templates.len(), 5);
        let keys: Vec<Option<u8>> = templates.iter().map(|template| template.key).collect();
        assert_eq!(keys, vec![Some(1), Some(2), Some(3), Some(4), Some(5)]);
        assert!(templates.iter().all(|template| template.in_table_menu));
    }

    #[test]
    fn expands_table_and_columns() {
        let columns = vec!["id".to_string(), "name".to_string()];
        let sql = expand("INSERT INTO {table} ({columns}) VALUES ();", "users", &columns, "shop", "");
        assert_eq!(sql, "INSERT INTO `users` (`id`, `name`) VALUES ();");
    }

    #[test]
    fn expands_database_and_selection_once() {
        let sql = expand("USE {database}; {selection}", "t", &[], "shop", "SELECT {table}");
        assert_eq!(sql, "USE `shop`; SELECT {table}");
    }

    #[test]
    fn quotes_backticks_in_names() {
        assert_eq!(expand("{table}", "we`ird", &[], "d", ""), "`we``ird`");
    }

    #[test]
    fn keeps_unicode_and_unknown_braces() {
        assert_eq!(expand("-- रमेश {x} {table}", "t", &[], "d", ""), "-- रमेश {x} `t`");
    }
}
