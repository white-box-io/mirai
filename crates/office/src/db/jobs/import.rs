//! Import a .sql file into a local database, streamed in chunks, with progress and cancel.

use anyhow::Result;
use std::fs::File;
use std::path::Path;

use super::filter::InsertFilter;
use super::progress::{CancelFlag, JobProgress, Reporter};
use super::stream::pipe_into_client;
use crate::mysql::{self, MysqlConnection, MysqlKind};

#[derive(Debug, Clone, Copy)]
pub struct ImportOptions {
    /// DROP DATABASE IF EXISTS, then create it again.
    pub replace: bool,
    /// Read the file as utf8mb4; when false it is read as latin1.
    pub utf8mb4: bool,
    /// Skip every INSERT INTO statement.
    pub structure_only: bool,
}

fn prepare_database_sql(local_db: &str, replace: bool) -> String {
    if replace {
        format!("DROP DATABASE IF EXISTS `{local_db}`; CREATE DATABASE `{local_db}` CHARACTER SET utf8mb4")
    } else {
        format!("CREATE DATABASE IF NOT EXISTS `{local_db}` CHARACTER SET utf8mb4")
    }
}

/// `statements_done` counts `;` + line break pairs seen in the file (an exact-enough progress number).
pub fn import_sql(local: &MysqlConnection, file: &Path, local_db: &str, options: ImportOptions, cancel: CancelFlag, progress: impl FnMut(&JobProgress)) -> Result<()> {
    anyhow::ensure!(local.kind == MysqlKind::Local, "imports go only into a Local connection");
    mysql::validate_identifier(local_db)?;
    let total_bytes = std::fs::metadata(file)?.len();
    let mut reporter = Reporter::new("preparing", progress);
    reporter.job.bytes_total = Some(total_bytes);
    reporter.announce();
    mysql::run(local, "information_schema", &prepare_database_sql(local_db, options.replace))?;
    let charset = if options.utf8mb4 { "utf8mb4" } else { "latin1" };
    let mut client = mysql::spawn_local_client(&paths::local_mysql(), local, charset, &[local_db.to_string()], true, false)?;
    let mut insert_filter = options.structure_only.then(InsertFilter::new);
    reporter.job.stage = "importing".to_string();
    reporter.announce();
    pipe_into_client(&mut client, File::open(file)?, None, &cancel, insert_filter.as_mut(), |chunk| reporter.streamed(chunk))?;
    reporter.job.stage = "done".to_string();
    reporter.announce();
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn replace_drops_then_creates_with_utf8mb4() {
        let sql = prepare_database_sql("shop", true);
        assert!(sql.starts_with("DROP DATABASE IF EXISTS `shop`;"));
        assert!(sql.contains("CREATE DATABASE `shop` CHARACTER SET utf8mb4"));
    }

    #[test]
    fn keep_existing_uses_if_not_exists() {
        assert!(prepare_database_sql("shop", false).contains("IF NOT EXISTS"));
    }

    #[test]
    fn live_connection_is_refused() {
        let live = MysqlConnection { kind: MysqlKind::Live, ..Default::default() };
        let options = ImportOptions { replace: false, utf8mb4: true, structure_only: false };
        let cancel = CancelFlag::default();
        assert!(import_sql(&live, Path::new("x.sql"), "shop", options, cancel, |_job| {}).is_err());
    }
}
