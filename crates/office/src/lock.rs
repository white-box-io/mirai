//! Office lock: in a locked project a worker task must list the files it owns, and it may start only
//! when each of them matches the server copy (so nobody works on a stale file). Read-only: one md5sum.

use crate::remote::{FileStatus, check_files};

/// Cheap part, no SSH: a task in a locked project must name its files.
pub fn owns_required(cwd: &str, owns: &[String]) -> Result<(), String> {
    match crate::connection_for(cwd) {
        Some(connection) if connection.office_lock && owns.is_empty() => Err(format!(
            "office lock is on for {}: give the task its files (owns), so Mirai can check them against the server first",
            connection.name
        )),
        _ => Ok(()),
    }
}

/// Full check (SSH, read-only). Blocking: call from a worker thread.
pub fn check_before_task(cwd: &str, owns: &[String]) -> Result<(), String> {
    owns_required(cwd, owns)?;
    let Some(connection) = crate::connection_for(cwd).filter(|connection| connection.office_lock) else { return Ok(()) };
    let checks = check_files(&connection, owns).map_err(|problem| format!("office lock: could not check the server ({problem})"))?;
    let stale: Vec<String> = checks.iter().filter(|check| matches!(check.status, FileStatus::Modified | FileStatus::RemoteOnly)).map(|check| check.file.clone()).collect();
    if stale.is_empty() {
        Ok(())
    } else {
        Err(format!("office lock: pull these first, the server copy is newer or missing here: {}", stale.join(", ")))
    }
}
