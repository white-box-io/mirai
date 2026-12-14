//! Compare one reference database with many others, on a Local connection only.

use anyhow::{Context, Result};

use super::differences::{Difference, schema_differences};
use crate::mysql::{self, MysqlConnection, MysqlKind};

/// Each result is the other database's name with its differences, or the error text for that database.
/// `progress(done, total, database)` is called before each database is read.
pub fn compare_many(
    local: &MysqlConnection,
    reference_db: &str,
    others: &[String],
    mut progress: impl FnMut(usize, usize, &str),
) -> Result<Vec<(String, Result<Vec<Difference>, String>)>> {
    anyhow::ensure!(local.kind == MysqlKind::Local, "compare runs on local copies only");
    let reference = mysql::schema(local, reference_db).with_context(|| format!("read schema of {reference_db}"))?;
    let mut results = Vec::new();
    for (position, other_db) in others.iter().enumerate() {
        progress(position, others.len(), other_db);
        let outcome = mysql::schema(local, other_db).map(|other| schema_differences(&reference, &other)).map_err(|error| format!("{error:#}"));
        results.push((other_db.clone(), outcome));
    }
    progress(others.len(), others.len(), "");
    Ok(results)
}

/// Seconds since the newest table of the database was created, which is when a pull loaded it
/// (dumps drop and create each table). None when the database has no tables or the query fails.
pub fn local_copy_age(local: &MysqlConnection, database: &str) -> Option<u64> {
    mysql::validate_identifier(database).ok()?;
    let sql = format!("SELECT TIMESTAMPDIFF(SECOND, MAX(CREATE_TIME), NOW()) FROM information_schema.TABLES WHERE TABLE_SCHEMA = '{database}'");
    let grid = mysql::run(local, "information_schema", &sql).ok()?;
    grid.rows.first()?.first()?.parse::<i64>().ok().map(|seconds| seconds.max(0) as u64)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn live_connection_is_refused() {
        let live = MysqlConnection { kind: MysqlKind::Live, ..Default::default() };
        assert!(compare_many(&live, "ref", &["other".to_string()], |_done, _total, _name| {}).is_err());
    }
}
