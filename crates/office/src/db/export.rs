//! Export query results to .xlsx. `export_all` reads the server in chunks, so no single Grid holds everything.

use anyhow::Result;
use rust_xlsxwriter::{Workbook, Worksheet};
use std::path::Path;

use super::paging;
use crate::mysql::{self, MysqlConnection};

const MAX_EXACT_DIGITS: usize = 15;

/// A cell becomes a number only when it is plain digits (optional minus, optional decimals), has no leading
/// zero (so `098...` mobile numbers stay text) and fits a double exactly.
pub fn cell_number(text: &str) -> Option<f64> {
    let unsigned = text.strip_prefix('-').unwrap_or(text);
    let (whole, fraction) = match unsigned.split_once('.') {
        Some((whole, fraction)) => (whole, Some(fraction)),
        None => (unsigned, None),
    };
    let digits_only = |part: &str| !part.is_empty() && part.chars().all(|character| character.is_ascii_digit());
    if !digits_only(whole) || fraction.is_some_and(|part| !digits_only(part)) {
        return None;
    }
    if whole.len() > 1 && whole.starts_with('0') {
        return None;
    }
    let digit_count = whole.len() + fraction.map_or(0, str::len);
    if digit_count > MAX_EXACT_DIGITS {
        return None;
    }
    text.parse::<f64>().ok().filter(|number| number.is_finite())
}

fn write_header(sheet: &mut Worksheet, columns: &[String]) -> Result<()> {
    for (column_index, name) in columns.iter().enumerate() {
        sheet.write_string(0, column_index as u16, name)?;
    }
    Ok(())
}

/// NULL comes back from the grid as the text "NULL" and becomes an empty cell.
fn write_row(sheet: &mut Worksheet, row_index: u32, row: &[String]) -> Result<()> {
    for (column_index, cell) in row.iter().enumerate() {
        if cell == "NULL" {
            continue;
        }
        match cell_number(cell) {
            Some(number) => sheet.write_number(row_index, column_index as u16, number)?,
            None => sheet.write_string(row_index, column_index as u16, cell)?,
        };
    }
    Ok(())
}

/// Writes a header and all rows; returns the number of data rows.
pub fn write_xlsx(path: &Path, columns: &[String], rows: impl Iterator<Item = Vec<String>>) -> Result<usize> {
    let mut workbook = Workbook::new();
    let sheet = workbook.add_worksheet();
    write_header(sheet, columns)?;
    let mut written = 0usize;
    for row in rows {
        written += 1;
        write_row(sheet, written as u32, &row)?;
    }
    workbook.save(path)?;
    Ok(written)
}

fn pick_cells(cells: &[String], column_indexes: &[usize]) -> Vec<String> {
    column_indexes.iter().map(|index| cells.get(*index).cloned().unwrap_or_default()).collect()
}

/// Pages through the whole query, `chunk` rows at a time. `column_indexes` keeps only those columns, in that
/// order (None keeps all). Returns the number of data rows written.
pub fn export_all(connection: &MysqlConnection, database: &str, sql: &str, column_indexes: Option<&[usize]>, path: &Path, chunk: usize, mut progress: impl FnMut(u64)) -> Result<u64> {
    anyhow::ensure!(chunk > 0, "chunk must be above zero");
    let mut workbook = Workbook::new();
    let sheet = workbook.add_worksheet();
    let mut written: u64 = 0;
    let mut page = 0usize;
    loop {
        let grid = match paging::page_sql(sql, page, chunk) {
            Some(wrapped) => mysql::run(connection, database, &wrapped)?,
            None => mysql::run(connection, database, sql)?,
        };
        if page == 0 {
            match column_indexes {
                Some(indexes) => write_header(sheet, &pick_cells(&grid.columns, indexes))?,
                None => write_header(sheet, &grid.columns)?,
            }
        }
        let rows_in_chunk = grid.rows.len();
        for row in &grid.rows {
            written += 1;
            match column_indexes {
                Some(indexes) => write_row(sheet, written as u32, &pick_cells(row, indexes))?,
                None => write_row(sheet, written as u32, row)?,
            }
        }
        progress(written);
        let was_wrapped = paging::is_pageable(sql);
        if !was_wrapped || rows_in_chunk < chunk {
            break;
        }
        page += 1;
    }
    workbook.save(path)?;
    Ok(written)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_numbers_become_numbers() {
        assert_eq!(cell_number("42"), Some(42.0));
        assert_eq!(cell_number("-3.5"), Some(-3.5));
        assert_eq!(cell_number("0"), Some(0.0));
        assert_eq!(cell_number("0.25"), Some(0.25));
    }

    #[test]
    fn leading_zero_stays_text() {
        assert_eq!(cell_number("098"), None);
        assert_eq!(cell_number("09876543210"), None);
        assert_eq!(cell_number("-007"), None);
    }

    #[test]
    fn non_numbers_stay_text() {
        for text in ["", "abc", "1e5", "+5", "1.", ".5", "1.2.3", "12 ", "NaN", "inf", "-"] {
            assert_eq!(cell_number(text), None, "{text}");
        }
    }

    #[test]
    fn long_digit_runs_stay_text() {
        assert_eq!(cell_number("1234567890123456"), None);
        assert_eq!(cell_number("123456789012345"), Some(123456789012345.0));
    }
}
