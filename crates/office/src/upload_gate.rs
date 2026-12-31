//! Agent uploads, in two steps with the user in between:
//! 1. `prepare` checks each file (pulled by Mirai, local backup exists, server unchanged since the pull) and stages
//!    a plan with a single-use token that expires in 5 minutes. Nothing is written to the server.
//! 2. `request` takes the token and the same file list and puts the plan in front of the user. The window shows it
//!    (`waiting`) and answers with `answer`; only an approved plan is uploaded, by the caller.
//! New files (not on the server) go only when the agent asked with `include_new`.
//! With "Upload without asking" on (off by default), step 2 skips the window and the plan goes at once. Every
//! agent upload, asked or not, is written to `~/.mirai/logs/agent_uploads.log` (`log_upload`).

use anyhow::{Context, Result, bail};
use serde::Serialize;
use std::collections::BTreeSet;
use std::sync::Mutex;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use crate::transport::{self, md5_hex};
use crate::{Connection, backup, remote, seen};

pub const TOKEN_LIFETIME: Duration = Duration::from_secs(5 * 60);
pub const ANSWER_WAIT: Duration = Duration::from_secs(5 * 60);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum PlanAction {
    Overwrite,
    Create,
    Skip,
}

#[derive(Debug, Clone, Serialize)]
pub struct PlanRow {
    pub file: String,
    pub action: PlanAction,
    pub reason: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct StagedPlan {
    pub token: Option<String>,
    pub project: String,
    pub destination: String,
    pub rows: Vec<PlanRow>,
}

struct Staged {
    token: String,
    connection: Connection,
    asked_files: BTreeSet<String>,
    rows: Vec<PlanRow>,
    created: Instant,
}

/// A plan waiting for the user's answer in the window.
#[derive(Debug, Clone)]
pub struct Waiting {
    pub id: u64,
    pub asked_by: String,
    pub project: String,
    pub destination: String,
    pub rows: Vec<PlanRow>,
}

struct WaitingEntry {
    shown: Waiting,
    answer: mpsc::Sender<bool>,
}

static STAGED: Mutex<Vec<Staged>> = Mutex::new(Vec::new());
static WAITING: Mutex<Vec<WaitingEntry>> = Mutex::new(Vec::new());
static COUNTER: Mutex<u64> = Mutex::new(0);

fn next_number() -> u64 {
    let mut counter = COUNTER.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    *counter += 1;
    *counter
}

fn new_token() -> String {
    let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|elapsed| elapsed.as_nanos()).unwrap_or_default();
    md5_hex(format!("{nanos}-{}-{}", std::process::id(), next_number()).as_bytes())
}

fn file_set(connection: &Connection, files: &[String]) -> Result<BTreeSet<String>> {
    files.iter().map(|file| connection.relative_path(file)).collect()
}

/// Decides one file from what Mirai knows: local copy, server md5 now, md5 at the last pull, local backups.
pub fn decide(has_local: bool, server_now: Option<&String>, last_seen: Option<&String>, local: Option<&String>, has_backup: bool, include_new: bool) -> (PlanAction, &'static str) {
    if !has_local {
        return (PlanAction::Skip, "no local file");
    }
    let Some(server_now) = server_now else {
        return if include_new { (PlanAction::Create, "new file on the server") } else { (PlanAction::Skip, "new file: not on the server; ask again with include_new") };
    };
    if Some(server_now) == local {
        return (PlanAction::Skip, "server already has these bytes");
    }
    if last_seen.is_none() {
        return (PlanAction::Skip, "never pulled through Mirai: run office_pull first");
    }
    if seen::upload_blocker(last_seen, Some(server_now), local, false).is_some() {
        return (PlanAction::Skip, "server copy changed since the pull: pull and merge first");
    }
    if !has_backup {
        return (PlanAction::Skip, "no local backup: run office_backup first");
    }
    (PlanAction::Overwrite, "replaces the server copy (server copy backed up first)")
}

/// Step 1. Writes nothing to the server. A token comes back only when at least one file would go.
pub fn prepare(connection: &Connection, files: &[String], include_new: bool) -> Result<StagedPlan> {
    if files.is_empty() {
        bail!("files is empty");
    }
    let asked_files = file_set(connection, files)?;
    let remote_paths: Vec<String> = asked_files.iter().map(|file| connection.remote_path(file)).collect::<Result<_>>()?;
    let server_hashes = transport::open(connection)?.md5(&remote_paths)?;
    let mut rows = Vec::new();
    for (file, remote_path) in asked_files.iter().zip(&remote_paths) {
        let local = connection.local_path(file);
        let local_hash = remote::local_md5(&local);
        let last_seen = seen::last_seen(connection, remote_path).or_else(|| crate::git_checkpoints::server_baseline(&local).map(|bytes| md5_hex(&bytes)));
        let has_backup = !backup::list_backups(connection, file).unwrap_or_default().is_empty();
        let (action, reason) = if connection.is_ignored(file) {
            (PlanAction::Skip, remote::IGNORED_NOTE)
        } else {
            decide(local.is_file(), server_hashes.get(remote_path), last_seen.as_ref(), local_hash.as_ref(), has_backup, include_new)
        };
        rows.push(PlanRow { file: file.clone(), action, reason: reason.to_string() });
    }
    let destination = format!("{}@{}:{}", connection.user, connection.host, connection.remote_root);
    let goes = rows.iter().any(|row| row.action != PlanAction::Skip);
    let token = goes.then(new_token);
    if let Some(token) = &token {
        let mut staged = STAGED.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        staged.retain(|plan| plan.created.elapsed() < TOKEN_LIFETIME);
        staged.push(Staged { token: token.clone(), connection: connection.clone(), asked_files, rows: rows.clone(), created: Instant::now() });
    }
    Ok(StagedPlan { token, project: connection.name.clone(), destination, rows })
}

/// Step 2. Burns the token, then waits (blocking) for the user's answer in the window, unless `ask_user` is
/// false (the user turned on "Upload without asking"). Every file check of step 1 still applies either way.
/// Ok((connection, files to upload)) only when the user approved or chose not to be asked.
pub fn request(connection: &Connection, token: &str, files: &[String], asked_by: &str, ask_user: bool) -> Result<(Connection, Vec<String>)> {
    let staged = {
        let mut staged = STAGED.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        let position = staged.iter().position(|plan| plan.token == token).context("unknown or used token: run office_prepare_upload again")?;
        staged.remove(position)
    };
    if staged.created.elapsed() >= TOKEN_LIFETIME {
        bail!("token expired: run office_prepare_upload again");
    }
    if staged.connection.local_root != connection.local_root || staged.asked_files != file_set(connection, files)? {
        bail!("file list differs from the prepared plan: the plan is discarded, run office_prepare_upload again");
    }
    let to_upload: Vec<String> = staged.rows.iter().filter(|row| row.action != PlanAction::Skip).map(|row| row.file.clone()).collect();
    if !ask_user {
        return Ok((staged.connection, to_upload));
    }
    let (answer, answered) = mpsc::channel();
    let shown = Waiting {
        id: next_number(),
        asked_by: asked_by.to_string(),
        project: staged.connection.name.clone(),
        destination: format!("{}@{}:{}", staged.connection.user, staged.connection.host, staged.connection.remote_root),
        rows: staged.rows.clone(),
    };
    let id = shown.id;
    WAITING.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).push(WaitingEntry { shown, answer });
    let approved = answered.recv_timeout(ANSWER_WAIT).unwrap_or(false);
    WAITING.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).retain(|entry| entry.shown.id != id);
    if !approved {
        bail!("the user did not approve this upload; nothing was sent");
    }
    Ok((staged.connection, to_upload))
}

fn upload_log_file() -> std::path::PathBuf {
    paths::mirai_dir().join("logs").join("agent_uploads.log")
}

/// One block per agent upload in `~/.mirai/logs/agent_uploads.log`: when, who asked, how it was approved, and
/// each file's result. Kept for uploads that skipped the approval, so the user can always see what went.
pub fn log_upload(connection: &Connection, asked_by: &str, approved: &str, results: &[remote::UploadResult]) {
    use std::io::Write as _;
    let mut text = format!(
        "[{}] {asked_by} -> {} ({}@{}:{}), {approved}\n",
        chrono::Local::now().format("%Y-%m-%d %H:%M:%S"),
        connection.name,
        connection.user,
        connection.host,
        connection.remote_root
    );
    for result in results {
        text.push_str(&format!("  {} {}: {}\n", if result.uploaded { "sent" } else { "not sent" }, result.file, result.note));
    }
    let path = upload_log_file();
    if let Some(folder) = path.parent() {
        let _ = std::fs::create_dir_all(folder);
    }
    if let Ok(mut file) = std::fs::OpenOptions::new().create(true).append(true).open(&path) {
        let _ = file.write_all(text.as_bytes());
    }
}

/// Plans waiting for the user, oldest first.
pub fn waiting() -> Vec<Waiting> {
    WAITING.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).iter().map(|entry| entry.shown.clone()).collect()
}

/// The user's answer from the window.
pub fn answer(id: u64, approved: bool) {
    let mut waiting = WAITING.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    if let Some(position) = waiting.iter().position(|entry| entry.shown.id == id) {
        let entry = waiting.remove(position);
        let _ = entry.answer.send(approved);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decisions() {
        let (old, new, mine) = ("a".to_string(), "b".to_string(), "c".to_string());
        assert_eq!(decide(false, Some(&old), Some(&old), None, true, false).0, PlanAction::Skip);
        assert_eq!(decide(true, None, None, Some(&mine), false, false).0, PlanAction::Skip, "new file needs include_new");
        assert_eq!(decide(true, None, None, Some(&mine), false, true).0, PlanAction::Create);
        assert_eq!(decide(true, Some(&old), None, Some(&mine), true, false).0, PlanAction::Skip, "never pulled");
        assert_eq!(decide(true, Some(&new), Some(&old), Some(&mine), true, false).0, PlanAction::Skip, "server changed");
        assert_eq!(decide(true, Some(&old), Some(&old), Some(&mine), false, false).0, PlanAction::Skip, "no backup");
        assert_eq!(decide(true, Some(&old), Some(&old), Some(&mine), true, false).0, PlanAction::Overwrite);
        assert_eq!(decide(true, Some(&mine), Some(&old), Some(&mine), true, false).0, PlanAction::Skip, "already same");
    }

    #[test]
    fn answer_reaches_the_waiting_request() {
        let (answer_sender, answered) = mpsc::channel();
        let shown = Waiting { id: 9_999, asked_by: "test".into(), project: "p".into(), destination: "d".into(), rows: Vec::new() };
        WAITING.lock().unwrap().push(WaitingEntry { shown, answer: answer_sender });
        assert!(waiting().iter().any(|plan| plan.id == 9_999));
        answer(9_999, true);
        assert_eq!(answered.recv_timeout(Duration::from_secs(1)), Ok(true));
        assert!(!waiting().iter().any(|plan| plan.id == 9_999));
    }
}
