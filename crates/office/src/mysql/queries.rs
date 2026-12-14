use super::*;

/// Runs SQL and logs it for the Activity view. Live: read-only rules apply.
pub fn run(connection: &MysqlConnection, database: &str, sql: &str) -> Result<Grid> {
    let start = std::time::Instant::now();
    let outcome = execute(connection, database, sql);
    record_query(connection, database, sql, &outcome, start.elapsed().as_millis());
    outcome
}

pub(crate) fn execute(connection: &MysqlConnection, database: &str, sql: &str) -> Result<Grid> {
    if !database.is_empty() {
        validate_identifier(database)?;
    }
    let checked = if connection.kind == MysqlKind::Live { crate::database::checked_query(sql)? } else { sql.to_string() };
    let _gate = live_gate(connection);
    let start = std::time::Instant::now();
    let grid = match connection.method {
        MysqlMethod::SshExec => {
            let output = run_over_ssh(
                connection,
                QUERY_SECONDS,
                &format!(
                    "mysql --defaults-extra-file=/dev/stdin --default-character-set=utf8mb4 --batch --connect-timeout=10 -e {}{}",
                    shell_quote(&checked),
                    if database.is_empty() { String::new() } else { format!(" {}", shell_quote(database)) }
                ),
            )?;
            parse_grid(&output, start)
        }
        MysqlMethod::Direct | MysqlMethod::Pipe => {
            let mut arguments = vec!["--batch".to_string()];
            if !database.is_empty() {
                arguments.push(database.to_string());
            }
            arguments.extend(["-e".to_string(), checked]);
            let bytes = run_local_client(&paths::local_mysql(), connection, &arguments, None)?;
            match connection.text_encoding {
                TextEncoding::Latin1Bytes => parse_grid_bytes(&bytes, start),
                TextEncoding::Utf8mb4 => parse_grid(&String::from_utf8_lossy(&bytes), start),
            }
        }
    };
    Ok(grid)
}

pub fn databases(connection: &MysqlConnection) -> Result<Vec<String>> {
    let grid = run(connection, "information_schema", "SHOW DATABASES")?;
    Ok(grid
        .rows
        .into_iter()
        .filter_map(|row| row.first().cloned())
        .filter(|name| !matches!(name.as_str(), "information_schema" | "performance_schema" | "mysql" | "sys"))
        .collect())
}

pub fn tables(connection: &MysqlConnection, database: &str) -> Result<Vec<String>> {
    validate_identifier(database)?;
    let grid = run(connection, database, "SHOW TABLES")?;
    Ok(grid.rows.into_iter().filter_map(|row| row.first().cloned()).collect())
}

pub fn columns(connection: &MysqlConnection, database: &str, table: &str) -> Result<Vec<Column>> {
    validate_identifier(database)?;
    validate_identifier(table)?;
    let grid = run(connection, database, &format!("SHOW FULL COLUMNS FROM `{}`", table))?;
    Ok(grid
        .rows
        .into_iter()
        .map(|row| Column {
            name: row.first().cloned().unwrap_or_default(),
            column_type: row.get(1).cloned().unwrap_or_default(),
            null: row.get(3).cloned().unwrap_or_default(),
            key: row.get(4).cloned().unwrap_or_default(),
            default: row.get(5).cloned().unwrap_or_default(),
            extra: row.get(6).cloned().unwrap_or_default(),
            collation: row.get(2).cloned().filter(|value| value != "NULL").unwrap_or_default(),
        })
        .collect())
}

pub fn indexes(connection: &MysqlConnection, database: &str, table: &str) -> Result<Vec<Index>> {
    validate_identifier(database)?;
    validate_identifier(table)?;
    let grid = run(connection, database, &format!("SHOW INDEX FROM `{table}`"))?;
    Ok(group_indexes(grid.rows.into_iter().map(|row| row.get(1..5).map(<[String]>::to_vec).unwrap_or_default()).collect()))
}

/// Rows of [non_unique, index name, position, column] → one Index per name, columns in order.
pub(super) fn group_indexes(rows: Vec<Vec<String>>) -> Vec<Index> {
    let mut grouped: BTreeMap<String, (bool, Vec<(usize, String)>)> = BTreeMap::new();
    for row in rows {
        let cell = |position: usize| row.get(position).cloned().unwrap_or_default();
        let position = cell(2).parse::<usize>().unwrap_or(0);
        grouped.entry(cell(1)).or_insert_with(|| (cell(0) == "0", Vec::new())).1.push((position, cell(3)));
    }
    grouped
        .into_iter()
        .map(|(name, (unique, mut columns))| {
            columns.sort_by_key(|(position, _)| *position);
            Index { name, unique, columns: columns.into_iter().map(|(_, column)| column).collect() }
        })
        .collect()
}

pub fn test(connection: &MysqlConnection) -> Result<String> {
    let grid = run(connection, "information_schema", "SELECT VERSION()")?;
    grid.rows.first().and_then(|row| row.first()).cloned().context("no version returned")
}

/// Table name → its columns and indexes.
pub type Schema = BTreeMap<String, (Vec<Column>, Vec<Index>)>;

/// Wraps text in single quotes for SQL, escaping backslashes and quotes.
pub fn sql_string_literal(text: &str) -> String {
    format!("'{}'", text.replace('\\', "\\\\").replace('\'', "''"))
}

/// Columns and indexes of every table in a database, in two queries (not two per table).
pub fn schema(connection: &MysqlConnection, database: &str) -> Result<Schema> {
    validate_identifier(database)?;
    let database_literal = sql_string_literal(database);
    let columns_sql = format!(
        "SELECT TABLE_NAME, COLUMN_NAME, COLUMN_TYPE, IS_NULLABLE, COLUMN_KEY, IFNULL(COLUMN_DEFAULT, 'NULL'), EXTRA, IFNULL(COLLATION_NAME, '') FROM information_schema.COLUMNS WHERE TABLE_SCHEMA = {database_literal} ORDER BY TABLE_NAME, ORDINAL_POSITION LIMIT {SCHEMA_ROW_LIMIT}"
    );
    let indexes_sql = format!(
        "SELECT TABLE_NAME, NON_UNIQUE, INDEX_NAME, SEQ_IN_INDEX, COLUMN_NAME FROM information_schema.STATISTICS WHERE TABLE_SCHEMA = {database_literal} ORDER BY TABLE_NAME, INDEX_NAME, SEQ_IN_INDEX LIMIT {SCHEMA_ROW_LIMIT}"
    );
    let mut tables = Schema::new();
    for row in run(connection, "information_schema", &columns_sql)?.rows {
        let cell = |position: usize| row.get(position).cloned().unwrap_or_default();
        let column = Column { name: cell(1), column_type: cell(2), null: cell(3), key: cell(4), default: cell(5), extra: cell(6), collation: cell(7) };
        tables.entry(cell(0)).or_default().0.push(column);
    }
    let mut index_rows: BTreeMap<String, Vec<Vec<String>>> = BTreeMap::new();
    for row in run(connection, "information_schema", &indexes_sql)?.rows {
        let table = row.first().cloned().unwrap_or_default();
        index_rows.entry(table).or_default().push(row[1..].to_vec());
    }
    for (table, rows) in index_rows {
        tables.entry(table).or_default().1 = group_indexes(rows);
    }
    Ok(tables)
}

/// Copies tables from a live database into a local one: one dump for all of them, one load. Never writes to live.
pub fn pull_tables(live: &MysqlConnection, live_db: &str, tables: &[String], local: &MysqlConnection, local_db: &str, mut progress: impl FnMut(usize, &str)) -> Result<Vec<PathBuf>> {
    validate_identifier(live_db)?;
    validate_identifier(local_db)?;
    anyhow::ensure!(!tables.is_empty(), "pick at least one table");
    for table in tables {
        validate_identifier(table)?;
    }
    anyhow::ensure!(live.kind == MysqlKind::Live, "source must be a Live connection");
    anyhow::ensure!(local.kind == MysqlKind::Local, "target must be a Local connection");
    let cancel = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let dump_file = crate::db::jobs::pull::pull_database(live, live_db, Some(tables.to_vec()), local, local_db, cancel, |job| progress(job.tables_done, &job.stage))?;
    Ok(vec![dump_file])
}

pub use crate::db::paging::{PagedGrid, run_page};
