//! Native office tools, replacing what remote-sync, fast-backup and mysql-mcp did, with settings per project.
//! Everything here is blocking: call it from a worker thread (`spawn_blocking`).
//!
//! Safety rules built in:
//! - Agents upload only through `upload_gate`: pulled, backed up, unchanged on the server, and approved by the
//!   user in the window. `remote::upload_files` itself is never an agent tool.
//! - Every pull backs up the local copy first; every upload backs up the server copy first.
//! - MySQL is read-only: one SELECT/SHOW/DESCRIBE/EXPLAIN, with a row limit and a time limit.

pub mod backup;
pub mod checks;
pub mod check_problems;
pub mod connection;
pub mod database;
pub mod db;
pub mod git_checkpoints;
pub mod hunks;
pub mod live_guard;
pub mod diff_hunks;
pub mod lock;
pub mod mysql;
pub mod mysql_compare;
pub mod remote;
pub mod secrets;
pub mod seen;
pub mod server_browse;
pub mod side_by_side;
pub mod transport;
pub mod upload_gate;
pub mod upload_list;
pub mod xlsx;

mod ftp_transport;
mod key_ssh;
mod known_hosts;
mod libssh_transport;
mod site_owner;

pub use db::{export as db_export, foreign_keys as db_foreign_keys, job_history as db_job_history, jobs as db_jobs, prefs as db_prefs, templates as db_templates};
pub use connection::{Connection, Connector, ProjectLink, connection_for, import_from_vscode};

/// Tests that point MIRAI_HOME at a scratch folder take this lock, so they never run at the same time.
#[cfg(test)]
pub(crate) static TEST_HOME_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
