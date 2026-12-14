//! Pull a live database (or some of its tables) into a local one, table by table, with progress and cancel.
//! Live is only read: one mysqldump per table, one live call at a time.

use anyhow::{Context, Result};
use std::collections::BTreeMap;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;

use super::progress::{CancelFlag, JobProgress, Reporter};
use super::stream::{cancelled_error, drain_stderr, finish_client, kill_client, pipe_into_client};
use crate::mysql::{self, DUMP_SECONDS, MysqlConnection, MysqlKind, MysqlMethod};
use crate::remote::shell_quote;

const DUMP_FLAGS: [&str; 4] = ["--single-transaction", "--quick", "--skip-lock-tables", "--no-tablespaces"];

/// Table name → (estimated rows, data bytes), from one information_schema query. Empty when it fails.
fn table_sizes(live: &MysqlConnection, live_db: &str) -> BTreeMap<String, (u64, u64)> {
    let sql = format!("SELECT TABLE_NAME, IFNULL(TABLE_ROWS, 0), IFNULL(DATA_LENGTH, 0) FROM information_schema.TABLES WHERE TABLE_SCHEMA = '{live_db}'");
    let Ok(grid) = mysql::run(live, "information_schema", &sql) else {
        return BTreeMap::new();
    };
    let number = |row: &Vec<String>, position: usize| row.get(position).and_then(|cell| cell.parse::<u64>().ok()).unwrap_or(0);
    grid.rows.iter().map(|row| (row[0].clone(), (number(row, 1), number(row, 2)))).collect()
}

fn dump_arguments(live_db: &str, table: &str) -> Vec<String> {
    let mut arguments: Vec<String> = DUMP_FLAGS.iter().map(|flag| flag.to_string()).collect();
    arguments.push(live_db.to_string());
    arguments.push(table.to_string());
    arguments
}

/// Appends one table's dump to `file`, counting bytes as they arrive.
fn dump_table<F: FnMut(&JobProgress)>(live: &MysqlConnection, live_db: &str, table: &str, file: &mut File, reporter: &mut Reporter<F>, cancel: &CancelFlag) -> Result<()> {
    let _gate = mysql::live_gate(live);
    if live.method == MysqlMethod::SshExec {
        let command = format!("mysqldump --defaults-extra-file=/dev/stdin --default-character-set=utf8mb4 {} {} {}", DUMP_FLAGS.join(" "), shell_quote(live_db), shell_quote(table));
        let text = mysql::run_over_ssh(live, DUMP_SECONDS, &command)?;
        file.write_all(text.as_bytes())?;
        reporter.streamed(text.as_bytes());
        return Ok(());
    }
    let mut client = mysql::spawn_local_client(&mysql::mysqldump_path()?, live, "utf8mb4", &dump_arguments(live_db, table), false, true)?;
    let mut stdout = client.child.stdout.take().context("dump output")?;
    let stderr_thread = drain_stderr(client.child.stderr.take());
    let mut buffer = vec![0u8; super::stream::CHUNK_BYTES];
    loop {
        if cancel.load(Ordering::Relaxed) {
            kill_client(&mut client.child);
            return Err(cancelled_error());
        }
        let read = stdout.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        file.write_all(&buffer[..read])?;
        reporter.streamed(&buffer[..read]);
    }
    finish_client(&mut client.child, stderr_thread)
}

/// Feeds bytes `start..end` of the dump file into the local database.
fn load_segment(local: &MysqlConnection, local_db: &str, dump_file: &Path, start: u64, end: u64, cancel: &CancelFlag) -> Result<()> {
    let mut reader = File::open(dump_file)?;
    reader.seek(SeekFrom::Start(start))?;
    let mut client = mysql::spawn_local_client(&paths::local_mysql(), local, "utf8mb4", &[local_db.to_string()], true, false)?;
    pipe_into_client(&mut client, reader, Some(end - start), cancel, None, |_chunk| {})
}

fn local_row_count(local: &MysqlConnection, local_db: &str, table: &str) -> u64 {
    let sql = format!("SELECT COUNT(*) FROM `{table}`");
    mysql::run(local, local_db, &sql).ok().and_then(|grid| grid.rows.first().and_then(|row| row.first()).and_then(|cell| cell.parse().ok())).unwrap_or(0)
}

fn check_names(live_db: &str, local_db: &str, tables: &[String]) -> Result<()> {
    mysql::validate_identifier(live_db)?;
    mysql::validate_identifier(local_db)?;
    for table in tables {
        mysql::validate_identifier(table)?;
    }
    Ok(())
}

/// `tables` None = every table. Returns the combined dump file under `db-pulls/<date>/<time>/`.
pub fn pull_database(
    live: &MysqlConnection,
    live_db: &str,
    tables: Option<Vec<String>>,
    local: &MysqlConnection,
    local_db: &str,
    cancel: CancelFlag,
    progress: impl FnMut(&JobProgress),
) -> Result<PathBuf> {
    anyhow::ensure!(live.kind == MysqlKind::Live, "source must be a Live connection");
    anyhow::ensure!(local.kind == MysqlKind::Local, "target must be a Local connection");
    let mut reporter = Reporter::new("listing tables", progress);
    reporter.announce();
    let table_list = match tables {
        Some(list) => list,
        None => mysql::tables(live, live_db)?,
    };
    anyhow::ensure!(!table_list.is_empty(), "pick at least one table");
    check_names(live_db, local_db, &table_list)?;
    let sizes = table_sizes(live, live_db);
    let known: Vec<(u64, u64)> = table_list.iter().filter_map(|table| sizes.get(table).copied()).collect();
    reporter.job.tables_total = table_list.len();
    reporter.job.rows_total = (!known.is_empty()).then(|| known.iter().map(|size| size.0).sum());
    reporter.job.bytes_total = (!known.is_empty()).then(|| known.iter().map(|size| size.1).sum());
    let folder = paths::mirai_dir().join("db-pulls").join(crate::backup::timestamp_folder());
    std::fs::create_dir_all(&folder)?;
    let dump_path = folder.join(format!("{live_db}.sql"));
    let mut dump_file = File::create(&dump_path)?;
    mysql::run(local, "information_schema", &format!("CREATE DATABASE IF NOT EXISTS `{local_db}` CHARACTER SET utf8mb4"))?;
    for table in &table_list {
        if cancel.load(Ordering::Relaxed) {
            return Err(cancelled_error());
        }
        reporter.job.current_table = table.clone();
        reporter.job.stage = "dumping".to_string();
        reporter.announce();
        let start = dump_file.metadata()?.len();
        dump_table(live, live_db, table, &mut dump_file, &mut reporter, &cancel)?;
        dump_file.flush()?;
        let end = dump_file.metadata()?.len();
        anyhow::ensure!(end > start, "the dump of {table} came back empty");
        reporter.job.stage = "loading".to_string();
        reporter.announce();
        load_segment(local, local_db, &dump_path, start, end, &cancel)?;
        reporter.job.rows_done += local_row_count(local, local_db, table);
        reporter.job.tables_done += 1;
        reporter.announce();
    }
    reporter.job.stage = "done".to_string();
    reporter.job.current_table.clear();
    reporter.announce();
    Ok(dump_path)
}
