//! Guards around the live (server) copy: pull and back up when a file is opened, and the pre-upload checklist.
//! The hash rules are plain functions so they can be tested without a server.

use anyhow::Result;
use std::path::PathBuf;

use crate::transport::{self, md5_hex};
use crate::{Connection, seen};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OpenAction {
    /// Live and local are the same bytes.
    InSync,
    /// The live copy does not exist.
    NotOnServer,
    /// Live differs and local has no edits: local is replaced (after a backup).
    PullSilently,
    /// Live differs and local has edits: nothing is overwritten, the user chooses.
    LiveIsNewer,
    /// On the project's ignore list: the live copy is not looked at.
    Ignored,
}

/// `baseline`: the live hash Mirai last saw. A local file that is not the baseline has edits of its own.
pub fn decide_open(local: Option<&str>, live: Option<&str>, baseline: Option<&str>, buffer_dirty: bool) -> OpenAction {
    let Some(live) = live else { return OpenAction::NotOnServer };
    if local == Some(live) {
        return OpenAction::InSync;
    }
    let Some(local) = local else { return OpenAction::PullSilently };
    let has_own_edits = buffer_dirty || baseline != Some(local);
    if has_own_edits { OpenAction::LiveIsNewer } else { OpenAction::PullSilently }
}

/// True when the live copy changed since our last pull (so an upload would overwrite someone else's change).
pub fn live_changed(last_seen: Option<&String>, live_now: Option<&String>, local: Option<&String>) -> bool {
    seen::upload_blocker(last_seen, live_now, local, false).is_some()
}

fn baseline_hash(connection: &Connection, remote_path: &str, local: &std::path::Path) -> Option<String> {
    seen::last_seen(connection, remote_path).or_else(|| crate::git_checkpoints::server_baseline(local).map(|bytes| md5_hex(&bytes)))
}

/// Background only. Backs up whatever differs, pulls when local has no edits of its own.
pub fn pull_on_open(connection: &Connection, file: &str, buffer_dirty: bool) -> Result<OpenAction> {
    if connection.is_ignored(&connection.relative_path(file)?) {
        return Ok(OpenAction::Ignored);
    }
    let remote_path = connection.remote_path(file)?;
    let local_path = connection.local_path(file);
    let transport = transport::open(connection)?;
    let live = transport.md5(std::slice::from_ref(&remote_path))?.remove(&remote_path);
    let local = crate::remote::local_md5(&local_path);
    let baseline = baseline_hash(connection, &remote_path, &local_path);
    let action = decide_open(local.as_deref(), live.as_deref(), baseline.as_deref(), buffer_dirty);
    match action {
        OpenAction::InSync => seen::remember(connection, &[(remote_path, live.unwrap_or_default())]),
        OpenAction::PullSilently => {
            let results = crate::remote::pull_files(connection, &[file.to_string()])?;
            if let Some(failed) = results.iter().find(|result| result.note.starts_with("FAILED")) {
                anyhow::bail!("{}", failed.note);
            }
        }
        OpenAction::LiveIsNewer => {
            crate::backup::backup_files(connection, &[file.to_string()])?;
        }
        OpenAction::NotOnServer | OpenAction::Ignored => {}
    }
    Ok(action)
}

#[derive(Debug, Clone)]
pub struct PreflightRow {
    pub path: PathBuf,
    pub relative: String,
    pub live_changed: bool,
    pub is_new: bool,
    pub added: usize,
    pub removed: usize,
}

/// Background only. One connection: live hashes for every file, then a line count of local against live.
pub fn upload_preflight(connection: &Connection, files: &[String]) -> Result<Vec<PreflightRow>> {
    let transport = transport::open(connection)?;
    let remote_paths: Vec<String> = files.iter().map(|file| connection.remote_path(file)).collect::<Result<_>>()?;
    let live_hashes = transport.md5(&remote_paths)?;
    let mut rows = Vec::new();
    for (file, remote_path) in files.iter().zip(&remote_paths) {
        let local_path = connection.local_path(file);
        let local = crate::remote::local_md5(&local_path);
        let live = live_hashes.get(remote_path);
        let last_seen = baseline_hash(connection, remote_path, &local_path);
        let changed = live_changed(last_seen.as_ref(), live, local.as_ref());
        let (added, removed) = match live {
            Some(live_hash) if Some(live_hash) != local.as_ref() => line_changes(transport.as_ref(), remote_path, &local_path),
            Some(_) => (0, 0),
            None => (std::fs::read_to_string(&local_path).map(|text| text.lines().count()).unwrap_or(0), 0),
        };
        rows.push(PreflightRow { path: local_path.clone(), relative: connection.relative_path(file).unwrap_or_else(|_| file.clone()), live_changed: changed, is_new: live.is_none(), added, removed });
    }
    Ok(rows)
}

fn line_changes(transport: &dyn transport::Transport, remote_path: &str, local_path: &std::path::Path) -> (usize, usize) {
    let live_text = transport.read_file(remote_path).map(|bytes| String::from_utf8_lossy(&bytes).into_owned()).unwrap_or_default();
    let local_text = std::fs::read_to_string(local_path).unwrap_or_default();
    crate::side_by_side::count_changes(&crate::side_by_side::align_lines(&live_text, &local_text))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn open_decision_follows_the_hashes() {
        assert_eq!(decide_open(Some("a"), Some("a"), Some("a"), false), OpenAction::InSync);
        assert_eq!(decide_open(Some("a"), None, Some("a"), false), OpenAction::NotOnServer);
        assert_eq!(decide_open(None, Some("b"), None, false), OpenAction::PullSilently);
        assert_eq!(decide_open(Some("a"), Some("b"), Some("a"), false), OpenAction::PullSilently, "clean local follows live");
        assert_eq!(decide_open(Some("a"), Some("b"), Some("a"), true), OpenAction::LiveIsNewer, "unsaved edits are never overwritten");
        assert_eq!(decide_open(Some("c"), Some("b"), Some("a"), false), OpenAction::LiveIsNewer, "edited on disk");
        assert_eq!(decide_open(Some("c"), Some("b"), None, false), OpenAction::LiveIsNewer, "unknown baseline is cautious");
    }

    #[test]
    fn live_changed_only_when_live_moved_past_what_we_saw() {
        let (old, new, mine) = ("a".to_string(), "b".to_string(), "c".to_string());
        assert!(!live_changed(Some(&old), Some(&old), Some(&mine)));
        assert!(live_changed(Some(&old), Some(&new), Some(&mine)));
        assert!(!live_changed(Some(&old), Some(&new), Some(&new)), "local already equals live");
        assert!(!live_changed(Some(&old), None, Some(&mine)), "new file on the server side");
        assert!(live_changed(None, Some(&new), Some(&mine)), "never seen counts as changed");
    }
}
