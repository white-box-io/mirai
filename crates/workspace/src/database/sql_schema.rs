//! Table and column names for completion in .sql files: read from the database linked to the project that holds
//! the file (a Local copy of it first, like `@table:` mentions), with one information_schema query.

use std::path::Path;

use office::mysql::{MysqlConnection, MysqlKind};

const SCHEMA_SQL: &str = "SELECT TABLE_NAME, COLUMN_NAME FROM information_schema.COLUMNS WHERE TABLE_SCHEMA = DATABASE() ORDER BY TABLE_NAME, ORDINAL_POSITION";

pub(crate) fn register_editor_schema_loader() {
    editor_pane::set_sql_schema_loader(schema_for_file);
}

/// Connections to try in order, and the database: a Local copy first, then the assigned one.
fn targets(path: &Path) -> Option<(Vec<MysqlConnection>, String)> {
    let project = office::connection::connection_for(&path.to_string_lossy()).filter(|project| !project.mysql_connection.is_empty() && !project.database.is_empty())?;
    let all = office::mysql::load();
    let assigned = all.iter().find(|connection| connection.id == project.mysql_connection)?.clone();
    let mut order: Vec<MysqlConnection> = Vec::new();
    if assigned.kind != MysqlKind::Local {
        order.extend(all.iter().filter(|connection| connection.kind == MysqlKind::Local && connection.default_database == project.database).cloned());
    }
    order.push(assigned);
    Some((order, project.database))
}

/// Rows of (table, column) grouped by table, keeping the database's order.
fn group(rows: Vec<Vec<String>>) -> editor_pane::SqlSchema {
    let mut schema: editor_pane::SqlSchema = Vec::new();
    for row in rows {
        let (Some(table), Some(column)) = (row.first(), row.get(1)) else { continue };
        match schema.last_mut() {
            Some((last, columns)) if last == table => columns.push(column.clone()),
            _ => schema.push((table.clone(), vec![column.clone()])),
        }
    }
    schema
}

fn schema_for_file(path: &Path) -> Option<editor_pane::SqlSchema> {
    let (connections, database) = targets(path)?;
    connections.iter().find_map(|connection| office::mysql::run(connection, &database, SCHEMA_SQL).ok()).map(|grid| group(grid.rows))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rows_group_by_table_in_order() {
        let rows = vec![vec!["orders".into(), "id".into()], vec!["orders".into(), "total".into()], vec!["users".into(), "id".into()]];
        assert_eq!(group(rows), vec![("orders".to_string(), vec!["id".to_string(), "total".to_string()]), ("users".to_string(), vec!["id".to_string()])]);
    }
}
