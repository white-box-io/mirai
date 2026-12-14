//! Text forms of one row for the clipboard: JSON and an INSERT statement.

fn json_text(value: &str) -> String {
    serde_json::to_string(value).unwrap_or_else(|_| "\"\"".into())
}

pub(crate) fn row_as_json(columns: &[String], values: &[String]) -> String {
    let pairs: Vec<String> = columns.iter().zip(values).map(|(column, value)| format!("  {}: {}", json_text(column), json_text(value))).collect();
    format!("{{\n{}\n}}", pairs.join(",\n"))
}

fn sql_literal(value: &str) -> String {
    if value == "NULL" {
        return "NULL".into();
    }
    format!("'{}'", value.replace('\\', "\\\\").replace('\'', "''"))
}

pub(crate) fn row_as_insert(table: &str, columns: &[String], values: &[String]) -> String {
    let names: Vec<String> = columns.iter().map(|column| format!("`{}`", column.replace('`', "``"))).collect();
    let literals: Vec<String> = values.iter().map(|value| sql_literal(value)).collect();
    format!("INSERT INTO `{}` ({}) VALUES ({});", table.replace('`', "``"), names.join(", "), literals.join(", "))
}
