//! Paged SELECT: wraps one SELECT in a LIMIT/OFFSET query and counts the full result with a second query.
//! Pages are 0-based. A user SQL that already has its own top-level LIMIT, or is not one SELECT, runs as-is.

use anyhow::Result;
use serde::Serialize;

use crate::mysql::{self, Grid, MysqlConnection};

#[derive(Debug, Clone, Serialize)]
pub struct PagedGrid {
    pub grid: Grid,
    pub total: Option<u64>,
    pub page: usize,
    pub page_size: usize,
}

struct Scan {
    has_semicolon: bool,
    has_limit: bool,
}

/// One pass over the SQL, skipping quoted text: finds a `;` and a top-level (not in parentheses) LIMIT word.
fn scan(sql: &str) -> Scan {
    let mut result = Scan { has_semicolon: false, has_limit: false };
    let mut quote: Option<char> = None;
    let mut escaped = false;
    let mut depth: i32 = 0;
    let mut word = String::new();
    for character in sql.chars().chain(std::iter::once(' ')) {
        if let Some(open_quote) = quote {
            if escaped {
                escaped = false;
            } else if character == '\\' && open_quote != '`' {
                escaped = true;
            } else if character == open_quote {
                quote = None;
            }
            continue;
        }
        if character.is_alphanumeric() || character == '_' {
            word.push(character);
            continue;
        }
        if depth == 0 && word.eq_ignore_ascii_case("limit") {
            result.has_limit = true;
        }
        word.clear();
        match character {
            '\'' | '"' | '`' => quote = Some(character),
            '(' => depth += 1,
            ')' => depth -= 1,
            ';' => result.has_semicolon = true,
            _ => {}
        }
    }
    result
}

pub fn strip_trailing_semicolon(sql: &str) -> &str {
    let trimmed = sql.trim();
    trimmed.strip_suffix(';').unwrap_or(trimmed).trim_end()
}

fn starts_with_select(sql: &str) -> bool {
    sql.get(..6).is_some_and(|start| start.eq_ignore_ascii_case("select")) && sql[6..].starts_with(|character: char| !character.is_alphanumeric() && character != '_')
}

/// True when the SQL is exactly one SELECT without its own LIMIT, so it can be wrapped.
pub fn is_pageable(sql: &str) -> bool {
    let statement = strip_trailing_semicolon(sql);
    let found = scan(statement);
    starts_with_select(statement) && !found.has_semicolon && !found.has_limit
}

/// `SELECT * FROM (<sql>) AS paged LIMIT n OFFSET m`, or None when the SQL cannot be wrapped.
pub fn page_sql(sql: &str, page: usize, page_size: usize) -> Option<String> {
    is_pageable(sql).then(|| format!("SELECT * FROM ({}\n) AS paged LIMIT {} OFFSET {}", strip_trailing_semicolon(sql), page_size, page * page_size))
}

pub fn count_sql(sql: &str) -> Option<String> {
    is_pageable(sql).then(|| format!("SELECT COUNT(*) FROM ({}\n) AS counted", strip_trailing_semicolon(sql)))
}

pub fn run_page(connection: &MysqlConnection, database: &str, sql: &str, page: usize, page_size: usize) -> Result<PagedGrid> {
    anyhow::ensure!(page_size > 0, "page size must be above zero");
    let (Some(wrapped), Some(counting)) = (page_sql(sql, page, page_size), count_sql(sql)) else {
        let grid = mysql::run(connection, database, sql)?;
        let total = starts_with_select(strip_trailing_semicolon(sql)).then(|| grid.rows.len() as u64);
        return Ok(PagedGrid { grid, total, page, page_size });
    };
    let grid = mysql::run(connection, database, &wrapped)?;
    let count_grid = mysql::run(connection, database, &counting)?;
    let total = count_grid.rows.first().and_then(|row| row.first()).and_then(|cell| cell.parse::<u64>().ok());
    Ok(PagedGrid { grid, total, page, page_size })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wraps_select_and_strips_semicolon() {
        let wrapped = page_sql("SELECT id FROM users;", 2, 50).unwrap();
        assert_eq!(wrapped, "SELECT * FROM (SELECT id FROM users\n) AS paged LIMIT 50 OFFSET 100");
        assert_eq!(count_sql("select 1 ;").unwrap(), "SELECT COUNT(*) FROM (select 1\n) AS counted");
    }

    #[test]
    fn own_limit_runs_as_is() {
        assert!(page_sql("SELECT * FROM t LIMIT 10", 0, 50).is_none());
        assert!(page_sql("SELECT * FROM t ORDER BY id desc limit 5, 10;", 0, 50).is_none());
    }

    #[test]
    fn limit_inside_parentheses_or_quotes_does_not_count() {
        assert!(is_pageable("SELECT * FROM (SELECT * FROM t LIMIT 5) x"));
        assert!(is_pageable("SELECT 'limit' AS word FROM t"));
        assert!(is_pageable("SELECT `limit` FROM t"));
    }

    #[test]
    fn not_a_single_select() {
        assert!(!is_pageable("DELETE FROM t"));
        assert!(!is_pageable("SELECT 1; SELECT 2"));
        assert!(!is_pageable("SHOW TABLES"));
        assert!(!is_pageable("selection"));
        assert!(is_pageable("SELECT 'a;b' FROM t"));
    }
}
