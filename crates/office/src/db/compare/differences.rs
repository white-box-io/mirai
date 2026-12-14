//! Differences between a reference schema and another schema, from the reference's point of view.

use serde::Serialize;

use crate::mysql::{Column, Index, Schema};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum DiffKind {
    MissingTable,
    ExtraTable,
    MissingColumn,
    ExtraColumn,
    TypeDiffers,
    DefaultDiffers,
    NullDiffers,
    MissingIndex,
    IndexDiffers,
    CharsetDiffers,
}

/// `name` is the column or index the difference is about (empty for table differences).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Difference {
    pub table: String,
    pub kind: DiffKind,
    pub name: String,
    pub reference: String,
    pub this_db: String,
}

fn difference(table: &str, kind: DiffKind, name: &str, reference: &str, this_db: &str) -> Difference {
    Difference { table: table.to_string(), kind, name: name.to_string(), reference: reference.to_string(), this_db: this_db.to_string() }
}

pub(crate) fn index_text(index: &Index) -> String {
    format!("{} ({})", if index.unique { "UNIQUE" } else { "INDEX" }, index.columns.join(", "))
}

fn column_differences(table: &str, reference: &Column, other: &Column, found: &mut Vec<Difference>) {
    let name = reference.name.as_str();
    if reference.column_type != other.column_type {
        found.push(difference(table, DiffKind::TypeDiffers, name, &reference.column_type, &other.column_type));
    }
    if reference.default != other.default {
        found.push(difference(table, DiffKind::DefaultDiffers, name, &reference.default, &other.default));
    }
    if reference.null != other.null {
        found.push(difference(table, DiffKind::NullDiffers, name, &reference.null, &other.null));
    }
    let both_have_collation = !reference.collation.is_empty() && !other.collation.is_empty();
    if both_have_collation && reference.collation != other.collation {
        found.push(difference(table, DiffKind::CharsetDiffers, name, &reference.collation, &other.collation));
    }
}

fn table_differences(table: &str, reference: &(Vec<Column>, Vec<Index>), other: &(Vec<Column>, Vec<Index>), found: &mut Vec<Difference>) {
    for column in &reference.0 {
        match other.0.iter().find(|candidate| candidate.name == column.name) {
            Some(other_column) => column_differences(table, column, other_column, found),
            None => found.push(difference(table, DiffKind::MissingColumn, &column.name, &column.column_type, "missing")),
        }
    }
    for column in &other.0 {
        if !reference.0.iter().any(|candidate| candidate.name == column.name) {
            found.push(difference(table, DiffKind::ExtraColumn, &column.name, "not in reference", &column.column_type));
        }
    }
    for index in &reference.1 {
        match other.1.iter().find(|candidate| candidate.name == index.name) {
            None => found.push(difference(table, DiffKind::MissingIndex, &index.name, &index_text(index), "missing")),
            Some(other_index) if index_text(other_index) != index_text(index) => {
                found.push(difference(table, DiffKind::IndexDiffers, &index.name, &index_text(index), &index_text(other_index)));
            }
            Some(_) => {}
        }
    }
}

/// Tables are visited in name order, columns and indexes in reference order, so the result is stable.
pub fn schema_differences(reference: &Schema, other: &Schema) -> Vec<Difference> {
    let mut found = Vec::new();
    for (table, reference_table) in reference {
        match other.get(table) {
            Some(other_table) => table_differences(table, reference_table, other_table, &mut found),
            None => found.push(difference(table, DiffKind::MissingTable, "", "exists", "missing")),
        }
    }
    for table in other.keys() {
        if !reference.contains_key(table) {
            found.push(difference(table, DiffKind::ExtraTable, "", "not in reference", "exists"));
        }
    }
    found
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub fn column(name: &str, column_type: &str, null: &str, default: &str) -> Column {
        Column { name: name.to_string(), column_type: column_type.to_string(), null: null.to_string(), default: default.to_string(), ..Default::default() }
    }

    pub fn index(name: &str, unique: bool, columns: &[&str]) -> Index {
        Index { name: name.to_string(), unique, columns: columns.iter().map(|text| text.to_string()).collect() }
    }

    pub fn schema_of(tables: Vec<(&str, Vec<Column>, Vec<Index>)>) -> Schema {
        tables.into_iter().map(|(name, columns, indexes)| (name.to_string(), (columns, indexes))).collect()
    }

    fn kinds(found: &[Difference]) -> Vec<DiffKind> {
        found.iter().map(|item| item.kind).collect()
    }

    #[test]
    fn same_schemas_have_no_differences() {
        let reference = schema_of(vec![("users", vec![column("id", "int(11)", "NO", "NULL")], vec![index("PRIMARY", true, &["id"])])]);
        assert!(schema_differences(&reference, &reference.clone()).is_empty());
    }

    #[test]
    fn missing_and_extra_tables() {
        let reference = schema_of(vec![("a", vec![], vec![]), ("b", vec![], vec![])]);
        let other = schema_of(vec![("b", vec![], vec![]), ("c", vec![], vec![])]);
        let found = schema_differences(&reference, &other);
        assert_eq!(kinds(&found), vec![DiffKind::MissingTable, DiffKind::ExtraTable]);
        assert_eq!(found[0].table, "a");
        assert_eq!(found[1].table, "c");
    }

    #[test]
    fn column_differences_by_kind() {
        let reference = schema_of(vec![("t", vec![column("id", "int(11)", "NO", "NULL"), column("name", "varchar(50)", "YES", "NULL"), column("age", "int", "YES", "0")], vec![])]);
        let other = schema_of(vec![("t", vec![column("id", "bigint(20)", "YES", "NULL"), column("age", "int", "YES", "5"), column("extra", "text", "YES", "NULL")], vec![])]);
        let found = schema_differences(&reference, &other);
        assert_eq!(
            kinds(&found),
            vec![DiffKind::TypeDiffers, DiffKind::NullDiffers, DiffKind::MissingColumn, DiffKind::DefaultDiffers, DiffKind::ExtraColumn]
        );
        assert_eq!(found[2].name, "name");
        assert_eq!(found[4].name, "extra");
    }

    #[test]
    fn collation_compared_only_when_both_known() {
        let mut reference_column = column("name", "varchar(50)", "YES", "NULL");
        reference_column.collation = "utf8mb4_general_ci".to_string();
        let mut other_column = column("name", "varchar(50)", "YES", "NULL");
        let reference = schema_of(vec![("t", vec![reference_column.clone()], vec![])]);
        assert!(schema_differences(&reference, &schema_of(vec![("t", vec![other_column.clone()], vec![])])).is_empty());
        other_column.collation = "latin1_swedish_ci".to_string();
        let found = schema_differences(&reference, &schema_of(vec![("t", vec![other_column], vec![])]));
        assert_eq!(kinds(&found), vec![DiffKind::CharsetDiffers]);
    }

    #[test]
    fn index_differences() {
        let reference = schema_of(vec![("t", vec![], vec![index("PRIMARY", true, &["id"]), index("by_name", false, &["name"]), index("pair", false, &["a", "b"])])]);
        let other = schema_of(vec![("t", vec![], vec![index("PRIMARY", true, &["id"]), index("pair", false, &["a", "c"])])]);
        let found = schema_differences(&reference, &other);
        assert_eq!(kinds(&found), vec![DiffKind::MissingIndex, DiffKind::IndexDiffers]);
        assert_eq!(found[0].name, "by_name");
        assert_eq!(found[1].this_db, "INDEX (a, c)");
    }
}
