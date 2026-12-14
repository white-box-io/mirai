//! Text for "Send schema to chat": a table's CREATE statement in a sql block, plus optional sample rows as a markdown table.

use office::mysql::Grid;

const CELL_MAX_CHARS: usize = 80;

pub fn schema_message(table: &str, create_statement: &str, samples: Option<&Grid>) -> String {
    let mut message = format!("Table `{table}`:\n```sql\n{}\n```", create_statement.trim());
    if let Some(grid) = samples.filter(|grid| !grid.columns.is_empty()) {
        message.push_str(&format!("\n\nSample rows ({}):\n{}", grid.rows.len(), markdown_table(grid)));
    }
    message
}

pub fn create_statement_of(grid: &Grid) -> Option<String> {
    let column = grid.columns.iter().position(|name| name.to_lowercase().starts_with("create"))?;
    grid.rows.first()?.get(column).map(|statement| statement.replace("\\n", "\n").replace("\\t", "  "))
}


fn markdown_table(grid: &Grid) -> String {
    let header = format!("| {} |", grid.columns.iter().map(|name| cell(name)).collect::<Vec<_>>().join(" | "));
    let divider = format!("|{}|", vec![" --- "; grid.columns.len()].join("|"));
    let rows = grid.rows.iter().map(|row| format!("| {} |", row.iter().map(|value| cell(value)).collect::<Vec<_>>().join(" | ")));
    std::iter::once(header).chain(std::iter::once(divider)).chain(rows).collect::<Vec<_>>().join("\n")
}

fn cell(value: &str) -> String {
    let flat = value.replace(['\n', '\r'], " ").replace('|', "\\|");
    if flat.chars().count() > CELL_MAX_CHARS {
        format!("{}...", flat.chars().take(CELL_MAX_CHARS).collect::<String>())
    } else {
        flat
    }
}
