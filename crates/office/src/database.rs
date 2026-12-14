//! The read-only rule for live MySQL connections: one statement, SELECT/SHOW/DESCRIBE/EXPLAIN only, and a
//! SELECT gets a LIMIT and a time limit. Heavy work: pull the tables to local MySQL and query them there.

use anyhow::{Result, bail};

const DEFAULT_ROW_LIMIT: u32 = 200;
const QUERY_SECONDS: u32 = 20;

/// Accepts only one read-only statement; adds a LIMIT to a SELECT that has none.
pub fn checked_query(sql: &str) -> Result<String> {
    let statement = sql.trim().trim_end_matches(';').trim();
    if statement.contains(';') {
        bail!("one statement only");
    }
    let first_word = statement.split_whitespace().next().unwrap_or_default().to_lowercase();
    if !matches!(first_word.as_str(), "select" | "show" | "describe" | "desc" | "explain") {
        bail!("read-only: SELECT, SHOW, DESCRIBE or EXPLAIN only");
    }
    let lower = statement.to_lowercase();
    if lower.starts_with("explain analyze") || lower.starts_with("explain analyse") {
        bail!("EXPLAIN ANALYZE runs the query; use plain EXPLAIN");
    }
    for forbidden in [" into outfile", " into dumpfile", "sleep(", "benchmark(", " for update", "lock in share mode"] {
        if lower.contains(forbidden) {
            bail!("not allowed in a live query: {}", forbidden.trim());
        }
    }
    if first_word == "select" {
        let with_hint = format!("SELECT /*+ MAX_EXECUTION_TIME({}) */{}", QUERY_SECONDS * 1000, &statement[6..]);
        let limited = if lower.contains(" limit ") { with_hint } else { format!("{with_hint} LIMIT {DEFAULT_ROW_LIMIT}") };
        return Ok(limited);
    }
    Ok(statement.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_read_only_single_statements_pass() {
        assert!(checked_query("DELETE FROM users").is_err());
        assert!(checked_query("select 1; drop table x").is_err());
        assert!(checked_query("SELECT * FROM t INTO OUTFILE '/tmp/x'").is_err());
        assert!(checked_query("SHOW TABLES").is_ok());
    }

    #[test]
    fn select_gets_a_limit_and_time_hint() {
        let query = checked_query("select id from users").unwrap();
        assert!(query.contains("MAX_EXECUTION_TIME(20000)"));
        assert!(query.ends_with("LIMIT 200"));
        assert!(!checked_query("select id from users limit 5").unwrap().ends_with("LIMIT 200"));
    }
}
