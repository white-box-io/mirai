//! SQL that makes another database match the reference. Never drops anything: extras become comments.

use std::collections::HashSet;

use super::differences::{DiffKind, Difference};
use crate::mysql::{Column, Index, Schema};

fn quote(name: &str) -> String {
    format!("`{}`", name.replace('`', "``"))
}

fn quote_text(text: &str) -> String {
    format!("'{}'", text.replace('\\', "\\\\").replace('\'', "''"))
}

fn default_clause(column: &Column) -> String {
    if column.default == "NULL" {
        return if column.null == "YES" { " DEFAULT NULL".to_string() } else { String::new() };
    }
    if column.default.to_ascii_uppercase().starts_with("CURRENT_TIMESTAMP") {
        return format!(" DEFAULT {}", column.default);
    }
    format!(" DEFAULT {}", quote_text(&column.default))
}

/// `name type [COLLATE x] NULL|NOT NULL [DEFAULT ...] [AUTO_INCREMENT]` as the reference defines it.
pub fn column_definition(column: &Column) -> String {
    let mut definition = format!("{} {}", quote(&column.name), column.column_type);
    if !column.collation.is_empty() {
        definition.push_str(&format!(" COLLATE {}", column.collation));
    }
    definition.push_str(if column.null == "NO" { " NOT NULL" } else { " NULL" });
    definition.push_str(&default_clause(column));
    if column.extra.to_ascii_lowercase().contains("auto_increment") {
        definition.push_str(" AUTO_INCREMENT");
    }
    definition
}

fn quoted_columns(index: &Index) -> String {
    index.columns.iter().map(|name| quote(name)).collect::<Vec<_>>().join(", ")
}

fn add_index_sql(table: &str, index: &Index) -> String {
    if index.name == "PRIMARY" {
        return format!("ALTER TABLE {} ADD PRIMARY KEY ({});", quote(table), quoted_columns(index));
    }
    let keyword = if index.unique { "CREATE UNIQUE INDEX" } else { "CREATE INDEX" };
    format!("{keyword} {} ON {} ({});", quote(&index.name), quote(table), quoted_columns(index))
}

fn reference_column<'a>(reference: &'a Schema, table: &str, name: &str) -> Option<&'a Column> {
    reference.get(table)?.0.iter().find(|column| column.name == name)
}

fn reference_index<'a>(reference: &'a Schema, table: &str, name: &str) -> Option<&'a Index> {
    reference.get(table)?.1.iter().find(|index| index.name == name)
}

/// One statement or comment per difference (one MODIFY per column however many parts differ).
pub fn fix_sql(reference_db: &str, differences: &[Difference], reference: &Schema) -> Vec<String> {
    let mut statements = Vec::new();
    let mut modified: HashSet<(String, String)> = HashSet::new();
    for item in differences {
        let table = quote(&item.table);
        match item.kind {
            DiffKind::MissingTable => statements.push(format!("CREATE TABLE {table} LIKE {}.{table};", quote(reference_db))),
            DiffKind::ExtraTable => statements.push(format!("-- table {} exists only here; not dropped", item.table)),
            DiffKind::ExtraColumn => statements.push(format!("-- column {}.{} exists only here; not dropped", item.table, item.name)),
            DiffKind::MissingColumn => {
                if let Some(column) = reference_column(reference, &item.table, &item.name) {
                    statements.push(format!("ALTER TABLE {table} ADD COLUMN {};", column_definition(column)));
                }
            }
            DiffKind::TypeDiffers | DiffKind::DefaultDiffers | DiffKind::NullDiffers | DiffKind::CharsetDiffers => {
                let first_time = modified.insert((item.table.clone(), item.name.clone()));
                if let (true, Some(column)) = (first_time, reference_column(reference, &item.table, &item.name)) {
                    statements.push(format!("ALTER TABLE {table} MODIFY COLUMN {};", column_definition(column)));
                }
            }
            DiffKind::MissingIndex => {
                if let Some(index) = reference_index(reference, &item.table, &item.name) {
                    statements.push(add_index_sql(&item.table, index));
                }
            }
            DiffKind::IndexDiffers => {
                statements.push(format!("-- index {}.{} differs ({} here, {} in reference); fix by hand, nothing dropped", item.table, item.name, item.this_db, item.reference));
            }
        }
    }
    statements
}

#[cfg(test)]
mod tests {
    use super::super::differences::schema_differences;
    use super::super::differences::tests::{column, index, schema_of};
    use super::*;

    #[test]
    fn column_definition_has_type_null_default() {
        let mut id = column("id", "int(11)", "NO", "NULL");
        id.extra = "auto_increment".to_string();
        assert_eq!(column_definition(&id), "`id` int(11) NOT NULL AUTO_INCREMENT");
        let mut name = column("name", "varchar(50)", "YES", "NULL");
        name.collation = "utf8mb4_general_ci".to_string();
        assert_eq!(column_definition(&name), "`name` varchar(50) COLLATE utf8mb4_general_ci NULL DEFAULT NULL");
        assert_eq!(column_definition(&column("age", "int", "NO", "0")), "`age` int NOT NULL DEFAULT '0'");
        assert_eq!(column_definition(&column("at", "timestamp", "NO", "CURRENT_TIMESTAMP")), "`at` timestamp NOT NULL DEFAULT CURRENT_TIMESTAMP");
        assert_eq!(column_definition(&column("note", "varchar(9)", "NO", "it's")), "`note` varchar(9) NOT NULL DEFAULT 'it''s'");
    }

    #[test]
    fn fixes_a_missing_table_and_column() {
        let reference = schema_of(vec![("a", vec![column("id", "int", "NO", "NULL"), column("tag", "varchar(10)", "YES", "NULL")], vec![]), ("b", vec![], vec![])]);
        let other = schema_of(vec![("a", vec![column("id", "int", "NO", "NULL")], vec![])]);
        let statements = fix_sql("shop", &schema_differences(&reference, &other), &reference);
        assert_eq!(statements, vec!["ALTER TABLE `a` ADD COLUMN `tag` varchar(10) NULL DEFAULT NULL;", "CREATE TABLE `b` LIKE `shop`.`b`;"]);
    }

    #[test]
    fn one_modify_per_column() {
        let reference = schema_of(vec![("a", vec![column("id", "bigint", "NO", "NULL")], vec![])]);
        let other = schema_of(vec![("a", vec![column("id", "int", "YES", "NULL")], vec![])]);
        let statements = fix_sql("shop", &schema_differences(&reference, &other), &reference);
        assert_eq!(statements, vec!["ALTER TABLE `a` MODIFY COLUMN `id` bigint NOT NULL;"]);
    }

    #[test]
    fn indexes_and_extras_never_drop() {
        let reference = schema_of(vec![(
            "a",
            vec![],
            vec![index("PRIMARY", true, &["id"]), index("by_mail", true, &["mail"]), index("by_name", false, &["first", "last"]), index("pair", false, &["a"])],
        )]);
        let other = schema_of(vec![("a", vec![column("old", "int", "YES", "NULL")], vec![index("pair", false, &["b"])]), ("z", vec![], vec![])]);
        let statements = fix_sql("shop", &schema_differences(&reference, &other), &reference);
        assert_eq!(statements[0], "-- column a.old exists only here; not dropped");
        assert_eq!(statements[1], "ALTER TABLE `a` ADD PRIMARY KEY (`id`);");
        assert_eq!(statements[2], "CREATE UNIQUE INDEX `by_mail` ON `a` (`mail`);");
        assert_eq!(statements[3], "CREATE INDEX `by_name` ON `a` (`first`, `last`);");
        assert!(statements[4].starts_with("-- index a.pair differs"));
        assert_eq!(statements[5], "-- table z exists only here; not dropped");
        assert!(statements.iter().all(|statement| !statement.to_ascii_uppercase().contains("DROP ")));
    }
}
