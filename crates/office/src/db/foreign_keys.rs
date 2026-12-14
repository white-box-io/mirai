//! Foreign keys of one table, read from information_schema through the normal read-only run path.

use anyhow::Result;

use crate::mysql::{self, MysqlConnection};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ForeignKey {
    pub name: String,
    pub column: String,
    pub referenced_table: String,
    pub referenced_column: String,
}

fn quoted(value: &str) -> String {
    format!("'{}'", value.replace('\\', "\\\\").replace('\'', "''"))
}

fn foreign_keys_sql(database: &str, table: &str) -> String {
    format!(
        "SELECT CONSTRAINT_NAME, COLUMN_NAME, REFERENCED_TABLE_NAME, REFERENCED_COLUMN_NAME FROM KEY_COLUMN_USAGE WHERE TABLE_SCHEMA = {} AND TABLE_NAME = {} AND REFERENCED_TABLE_NAME IS NOT NULL ORDER BY CONSTRAINT_NAME, ORDINAL_POSITION LIMIT 1000",
        quoted(database),
        quoted(table)
    )
}

pub fn foreign_keys(connection: &MysqlConnection, database: &str, table: &str) -> Result<Vec<ForeignKey>> {
    let grid = mysql::run(connection, "information_schema", &foreign_keys_sql(database, table))?;
    let keys = grid.rows.into_iter().map(|row| {
        let cell = |position: usize| row.get(position).cloned().unwrap_or_default();
        ForeignKey { name: cell(0), column: cell(1), referenced_table: cell(2), referenced_column: cell(3) }
    });
    Ok(keys.collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sql_escapes_quotes() {
        let sql = foreign_keys_sql("shop", "o'rders");
        assert!(sql.contains("TABLE_NAME = 'o''rders'"));
    }
}
