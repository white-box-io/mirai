//! Quick look at a .sql file before importing it.

use anyhow::Result;
use serde::Serialize;
use std::fs::File;
use std::io::{BufRead, BufReader, Read};
use std::path::Path;

const HEAD_BYTES: u64 = 2 * 1024 * 1024;

#[derive(Debug, Clone, Serialize)]
pub struct SqlFileSummary {
    pub bytes: u64,
    pub create_tables: usize,
    pub charset: Option<String>,
}

fn word_after(text: &str, marker: &str) -> Option<String> {
    let start = text.find(marker)? + marker.len();
    let word: String = text[start..].chars().take_while(|character| character.is_alphanumeric() || *character == '_').collect();
    (!word.is_empty()).then_some(word)
}

/// `SET NAMES x` first (top of a mysqldump), else the first `DEFAULT CHARSET=x`.
pub fn detect_charset(head: &str) -> Option<String> {
    word_after(head, "SET NAMES ").or_else(|| word_after(head, "DEFAULT CHARSET="))
}

/// Counts lines that start with CREATE TABLE.
pub fn count_create_tables(mut reader: impl BufRead) -> Result<usize> {
    let mut line = Vec::new();
    let mut count = 0;
    loop {
        line.clear();
        if reader.read_until(b'\n', &mut line)? == 0 {
            break;
        }
        if line.len() >= 12 && line[..12].eq_ignore_ascii_case(b"CREATE TABLE") {
            count += 1;
        }
    }
    Ok(count)
}

pub fn sql_file_summary(path: &Path) -> Result<SqlFileSummary> {
    let bytes = std::fs::metadata(path)?.len();
    let mut head = Vec::new();
    File::open(path)?.take(HEAD_BYTES).read_to_end(&mut head)?;
    let charset = detect_charset(&String::from_utf8_lossy(&head));
    let create_tables = count_create_tables(BufReader::new(File::open(path)?))?;
    Ok(SqlFileSummary { bytes, create_tables, charset })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    #[test]
    fn counts_create_tables() {
        let text = "-- dump\nCREATE TABLE `a` (\n  id int\n);\nINSERT INTO a VALUES ('CREATE TABLE x');\nCREATE TABLE IF NOT EXISTS b (\n);\n";
        assert_eq!(count_create_tables(Cursor::new(text)).unwrap(), 2);
    }

    #[test]
    fn detects_charset_from_set_names() {
        assert_eq!(detect_charset("/*!40101 SET NAMES utf8mb4 */;\n) DEFAULT CHARSET=latin1;").as_deref(), Some("utf8mb4"));
    }

    #[test]
    fn detects_charset_from_table_options() {
        assert_eq!(detect_charset(") ENGINE=InnoDB DEFAULT CHARSET=latin1;").as_deref(), Some("latin1"));
        assert_eq!(detect_charset("nothing here"), None);
    }
}
