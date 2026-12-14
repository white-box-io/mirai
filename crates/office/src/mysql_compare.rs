//! Schema comparison between two MySQL connections: tables, columns, and indexes.

use anyhow::{Context, Result};
use serde::Serialize;
use std::collections::HashSet;

use crate::mysql::{MysqlConnection, Column, Index};

pub use crate::db::compare::{DiffKind, Difference, compare_many, fix_sql, local_copy_age, schema_differences};

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum TableStatus {
    Same,
    MissingInB,
    MissingInA,
    Different,
}

#[derive(Debug, Clone, Serialize)]
pub struct ColumnChange {
    pub name: String,
    pub a_type: String,
    pub b_type: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct IndexChange {
    pub name: String,
    pub a_desc: String,
    pub b_desc: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct TableDiff {
    pub table: String,
    pub status: TableStatus,
    pub columns_only_in_a: Vec<String>,
    pub columns_only_in_b: Vec<String>,
    pub columns_changed: Vec<ColumnChange>,
    pub indexes_only_in_a: Vec<String>,
    pub indexes_only_in_b: Vec<String>,
    pub indexes_changed: Vec<IndexChange>,
}

fn column_desc(column: &Column) -> String {
    format!("{} {}{}", column.column_type, column.null, if column.key.is_empty() { String::new() } else { format!(" {}", column.key) })
}

fn index_desc(index: &Index) -> String {
    format!("{} ({})", if index.unique { "UNIQUE" } else { "INDEX" }, index.columns.join(", "))
}

pub fn diff_table(a_cols: &[Column], a_idx: &[Index], b_cols: &[Column], b_idx: &[Index]) -> TableDiff {
    let a_col_names: HashSet<&str> = a_cols.iter().map(|col| col.name.as_str()).collect();
    let b_col_names: HashSet<&str> = b_cols.iter().map(|col| col.name.as_str()).collect();
    
    let columns_only_in_a: Vec<String> = a_col_names.difference(&b_col_names).map(|name| name.to_string()).collect();
    let columns_only_in_b: Vec<String> = b_col_names.difference(&a_col_names).map(|name| name.to_string()).collect();
    
    let mut columns_changed = Vec::new();
    for a_col in a_cols {
        if let Some(b_col) = b_cols.iter().find(|col| col.name == a_col.name) {
            let a_desc = column_desc(a_col);
            let b_desc = column_desc(b_col);
            if a_desc != b_desc {
                columns_changed.push(ColumnChange { name: a_col.name.clone(), a_type: a_desc, b_type: b_desc });
            }
        }
    }
    
    let a_idx_names: HashSet<&str> = a_idx.iter().map(|idx| idx.name.as_str()).collect();
    let b_idx_names: HashSet<&str> = b_idx.iter().map(|idx| idx.name.as_str()).collect();
    
    let indexes_only_in_a: Vec<String> = a_idx_names.difference(&b_idx_names).map(|name| name.to_string()).collect();
    let indexes_only_in_b: Vec<String> = b_idx_names.difference(&a_idx_names).map(|name| name.to_string()).collect();
    
    let mut indexes_changed = Vec::new();
    for a_index in a_idx {
        if let Some(b_index) = b_idx.iter().find(|idx| idx.name == a_index.name) {
            let a_desc = index_desc(a_index);
            let b_desc = index_desc(b_index);
            if a_desc != b_desc {
                indexes_changed.push(IndexChange { name: a_index.name.clone(), a_desc, b_desc });
            }
        }
    }
    
    let status = if columns_only_in_a.is_empty() && columns_only_in_b.is_empty() && columns_changed.is_empty() && indexes_only_in_a.is_empty() && indexes_only_in_b.is_empty() && indexes_changed.is_empty() {
        TableStatus::Same
    } else {
        TableStatus::Different
    };
    
    TableDiff {
        table: String::new(),
        status,
        columns_only_in_a,
        columns_only_in_b,
        columns_changed,
        indexes_only_in_a,
        indexes_only_in_b,
        indexes_changed,
    }
}

pub fn compare(
    a: &MysqlConnection,
    a_db: &str,
    b: &MysqlConnection,
    b_db: &str,
    tables: &[String],
) -> Result<Vec<TableDiff>> {
    let a_schema = crate::mysql::schema(a, a_db).context("read schema of A")?;
    let b_schema = crate::mysql::schema(b, b_db).context("read schema of B")?;
    let a_tables: Vec<String> = a_schema.keys().cloned().collect();
    let b_tables: Vec<String> = b_schema.keys().cloned().collect();

    let tables_to_compare = if tables.is_empty() { a_tables.clone() } else { tables.to_vec() };
    
    let a_set: HashSet<&str> = a_tables.iter().map(|s| s.as_str()).collect();
    let b_set: HashSet<&str> = b_tables.iter().map(|s| s.as_str()).collect();
    
    let mut results = Vec::new();
    for table in &tables_to_compare {
        let in_a = a_set.contains(table.as_str());
        let in_b = b_set.contains(table.as_str());
        
        let mut diff = match (in_a, in_b) {
            (true, true) => {
                let (a_cols, a_idx) = &a_schema[table];
                let (b_cols, b_idx) = &b_schema[table];
                diff_table(a_cols, a_idx, b_cols, b_idx)
            }
            (true, false) => TableDiff {
                table: table.clone(),
                status: TableStatus::MissingInB,
                columns_only_in_a: Vec::new(),
                columns_only_in_b: Vec::new(),
                columns_changed: Vec::new(),
                indexes_only_in_a: Vec::new(),
                indexes_only_in_b: Vec::new(),
                indexes_changed: Vec::new(),
            },
            (false, true) => TableDiff {
                table: table.clone(),
                status: TableStatus::MissingInA,
                columns_only_in_a: Vec::new(),
                columns_only_in_b: Vec::new(),
                columns_changed: Vec::new(),
                indexes_only_in_a: Vec::new(),
                indexes_only_in_b: Vec::new(),
                indexes_changed: Vec::new(),
            },
            (false, false) => continue,
        };
        diff.table = table.clone();
        results.push(diff);
    }
    
    Ok(results)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mysql::{Column, Index};

    fn make_column(name: &str, column_type: &str, null: &str, key: &str) -> Column {
        Column {
            name: name.to_string(),
            column_type: column_type.to_string(),
            null: null.to_string(),
            key: key.to_string(),
            default: String::new(),
            extra: String::new(),
            collation: String::new(),
        }
    }

    fn make_index(name: &str, unique: bool, columns: &[&str]) -> Index {
        Index { name: name.to_string(), unique, columns: columns.iter().map(|s| s.to_string()).collect() }
    }

    #[test]
    fn identical_tables_are_same() {
        let cols = vec![make_column("id", "int(11)", "NO", "PRI"), make_column("name", "varchar(100)", "YES", "")];
        let idx = vec![make_index("PRIMARY", true, &["id"])];
        let diff = diff_table(&cols, &idx, &cols, &idx);
        assert_eq!(diff.status, TableStatus::Same);
        assert!(diff.columns_only_in_a.is_empty());
        assert!(diff.columns_changed.is_empty());
    }

    #[test]
    fn detects_column_only_in_a() {
        let a_cols = vec![make_column("id", "int", "NO", ""), make_column("extra", "varchar(50)", "YES", "")];
        let b_cols = vec![make_column("id", "int", "NO", "")];
        let diff = diff_table(&a_cols, &[], &b_cols, &[]);
        assert_eq!(diff.status, TableStatus::Different);
        assert_eq!(diff.columns_only_in_a, vec!["extra"]);
        assert!(diff.columns_only_in_b.is_empty());
    }

    #[test]
    fn detects_column_only_in_b() {
        let a_cols = vec![make_column("id", "int", "NO", "")];
        let b_cols = vec![make_column("id", "int", "NO", ""), make_column("new_field", "text", "YES", "")];
        let diff = diff_table(&a_cols, &[], &b_cols, &[]);
        assert_eq!(diff.status, TableStatus::Different);
        assert!(diff.columns_only_in_a.is_empty());
        assert_eq!(diff.columns_only_in_b, vec!["new_field"]);
    }

    #[test]
    fn detects_column_type_change() {
        let a_cols = vec![make_column("id", "int(11)", "NO", "PRI")];
        let b_cols = vec![make_column("id", "bigint(20)", "NO", "PRI")];
        let diff = diff_table(&a_cols, &[], &b_cols, &[]);
        assert_eq!(diff.status, TableStatus::Different);
        assert_eq!(diff.columns_changed.len(), 1);
        assert_eq!(diff.columns_changed[0].name, "id");
        assert!(diff.columns_changed[0].a_type.contains("int(11)"));
        assert!(diff.columns_changed[0].b_type.contains("bigint(20)"));
    }

    #[test]
    fn detects_index_differences() {
        let a_idx = vec![make_index("PRIMARY", true, &["id"]), make_index("name_idx", false, &["name"])];
        let b_idx = vec![make_index("PRIMARY", true, &["id"]), make_index("email_idx", false, &["email"])];
        let diff = diff_table(&[], &a_idx, &[], &b_idx);
        assert_eq!(diff.status, TableStatus::Different);
        assert_eq!(diff.indexes_only_in_a, vec!["name_idx"]);
        assert_eq!(diff.indexes_only_in_b, vec!["email_idx"]);
    }

    #[test]
    fn detects_index_column_change() {
        let a_idx = vec![make_index("compound", false, &["a", "b"])];
        let b_idx = vec![make_index("compound", false, &["a", "c"])];
        let diff = diff_table(&[], &a_idx, &[], &b_idx);
        assert_eq!(diff.status, TableStatus::Different);
        assert_eq!(diff.indexes_changed.len(), 1);
        assert!(diff.indexes_changed[0].a_desc.contains("a, b"));
        assert!(diff.indexes_changed[0].b_desc.contains("a, c"));
    }
}
