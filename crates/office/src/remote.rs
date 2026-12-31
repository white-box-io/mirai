//! Server side, through a `Transport` picked from the connector: ssh.exe with a key, ssh or SFTP with a password
//! or key (libssh2), or FTP. See `transport.rs`.
//! check = one batched md5; pull = back up the local copy, then download; diff = download to temp and compare.
//! `upload_files` is for the window's Upload button only: it backs up the server copy first, then fixes ownership
//! (SSH only).
//! Many-file pulls and uploads run `PARALLEL_TRANSFERS` files at once, each worker on its own kept login.

use anyhow::{Result, bail};
use serde::Serialize;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc;

use crate::backup::{copy_with_folders, timestamp_folder};
use crate::transport::{self, Transport, md5_hex};
use crate::{Connection, seen};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum FileStatus {
    /// Same bytes locally and on the server: safe to edit.
    Same,
    /// The server copy differs: the local copy is stale.
    Modified,
    LocalOnly,
    RemoteOnly,
    MissingBoth,
}

#[derive(Debug, Clone, Serialize)]
pub struct FileCheck {
    pub file: String,
    pub status: FileStatus,
    pub remote_path: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct PullResult {
    pub file: String,
    pub status: FileStatus,
    pub downloaded: bool,
    pub backed_up_to: Option<PathBuf>,
    pub note: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct UploadResult {
    pub file: String,
    pub uploaded: bool,
    pub server_backup: Option<PathBuf>,
    pub note: String,
}

pub const IGNORED_NOTE: &str = "on this project's ignore list; skipped";

/// 'text' for a POSIX shell.
pub fn shell_quote(text: &str) -> String {
    format!("'{}'", text.replace('\'', "'\\''"))
}

/// "Test connection": logs in and reports the server's name, or why it failed.
pub fn test_connection(connection: &Connection) -> Result<String> {
    transport::open(connection)?.describe()
}

/// Runs one shell command on the server and returns its stdout as text. SSH connectors only (database tools use it).
/// A remote command that fails quietly (e.g. `md5sum` of a missing file with `2>/dev/null`) gives empty text.
pub fn run_ssh(connection: &Connection, remote_command: &str, stdin_text: Option<&str>) -> Result<String> {
    let transport = transport::open(connection)?;
    if !transport.has_shell() {
        bail!("database and shell tools need protocol SSH; this connector uses {}.", connection.protocol_name().to_uppercase());
    }
    let (ok, stdout, stderr) = transport.run(remote_command, stdin_text.map(str::as_bytes))?;
    if !ok && stdout.is_empty() && !stderr.is_empty() {
        bail!("server command failed: {stderr}");
    }
    Ok(String::from_utf8_lossy(&stdout).into_owned())
}

/// Server file → local file.
fn download(transport: &dyn Transport, remote_path: &str, local: &Path) -> Result<()> {
    let bytes = transport.read_file(remote_path)?;
    if let Some(parent) = local.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(local, bytes)?;
    Ok(())
}

pub fn local_md5(path: &Path) -> Option<String> {
    let bytes = std::fs::read(path).ok()?;
    Some(md5_hex(&bytes))
}

/// `md5sum` lines → remote path → hash. Missing files print nothing.
pub fn parse_md5sum(output: &str) -> HashMap<String, String> {
    output
        .lines()
        .filter_map(|line| {
            let (hash, path) = line.split_once(char::is_whitespace)?;
            (hash.len() == 32 && hash.chars().all(|character| character.is_ascii_hexdigit())).then(|| (path.trim().trim_start_matches('*').to_string(), hash.to_string()))
        })
        .collect()
}

fn classify(local: Option<&String>, remote: Option<&String>) -> FileStatus {
    match (local, remote) {
        (Some(local), Some(remote)) if local == remote => FileStatus::Same,
        (Some(_), Some(_)) => FileStatus::Modified,
        (Some(_), None) => FileStatus::LocalOnly,
        (None, Some(_)) => FileStatus::RemoteOnly,
        (None, None) => FileStatus::MissingBoth,
    }
}

/// Read-only: compares the given files with the server in one connection.
pub fn check_files(connection: &Connection, files: &[String]) -> Result<Vec<FileCheck>> {
    check_files_with(connection, transport::open(connection)?.as_ref(), files)
}

fn check_files_with(connection: &Connection, transport: &dyn Transport, files: &[String]) -> Result<Vec<FileCheck>> {
    let remote_paths: Vec<String> = files.iter().map(|file| connection.remote_path(file)).collect::<Result<_>>()?;
    let remote_hashes = transport.md5(&remote_paths)?;
    let mut same_as_local = Vec::new();
    let checks = files
        .iter()
        .zip(remote_paths)
        .map(|(file, remote_path)| {
            let local = local_md5(&connection.local_path(file));
            let status = classify(local.as_ref(), remote_hashes.get(&remote_path));
            if let (FileStatus::Same, Some(hash)) = (status, local) {
                same_as_local.push((remote_path.clone(), hash));
            }
            FileCheck { file: file.clone(), status, remote_path }
        })
        .collect();
    seen::remember(connection, &same_as_local);
    Ok(checks)
}

/// Brings stale or missing files down from the server. Backs up each local copy first. Never uploads.
pub fn pull_files(connection: &Connection, files: &[String]) -> Result<Vec<PullResult>> {
    let mut results = Vec::new();
    pull_files_each(connection, files, |result| {
        results.push(result);
        true
    })?;
    Ok(results)
}

/// How many files move at once in a pull or upload. Each worker logs in on its own, so a server that caps
/// logins per user still gets at most this many.
const PARALLEL_TRANSFERS: usize = 4;

/// Runs `work` over `items` on up to `PARALLEL_TRANSFERS` threads, each with its own kept login, and hands
/// every result to `on_done` on the calling thread, in the order they finish. `on_done` returns false to stop:
/// no new item starts, and files already on their way are still reported. Fails only when no worker could log in.
fn in_parallel<T: Sync, R: Send>(connection: &Connection, items: &[T], work: impl Fn(&dyn Transport, &T) -> R + Sync, mut on_done: impl FnMut(R) -> bool) -> Result<()> {
    if items.is_empty() {
        return Ok(());
    }
    let next = AtomicUsize::new(0);
    let stop = AtomicBool::new(false);
    let workers = PARALLEL_TRANSFERS.min(items.len());
    let (sender, receiver) = mpsc::channel::<R>();
    let login_errors: Vec<anyhow::Error> = std::thread::scope(|scope| {
        let handles: Vec<_> = (0..workers)
            .map(|_| {
                let sender = sender.clone();
                let (next, stop, work) = (&next, &stop, &work);
                scope.spawn(move || -> Option<anyhow::Error> {
                    let transport = match transport::open_kept(connection) {
                        Ok(transport) => transport,
                        Err(error) => return Some(error),
                    };
                    while !stop.load(Ordering::Relaxed) {
                        let Some(item) = items.get(next.fetch_add(1, Ordering::Relaxed)) else { break };
                        if sender.send(work(transport.as_ref(), item)).is_err() {
                            break;
                        }
                    }
                    None
                })
            })
            .collect();
        drop(sender);
        for result in receiver.iter() {
            if !on_done(result) {
                stop.store(true, Ordering::Relaxed);
            }
        }
        handles.into_iter().filter_map(|handle| handle.join().ok().flatten()).collect()
    });
    if login_errors.len() == workers {
        if let Some(error) = login_errors.into_iter().next() {
            return Err(error);
        }
    }
    Ok(())
}

/// Splits off files on the project's ignore list: they are reported, never downloaded over the local copy.
fn without_ignored(connection: &Connection, files: &[String]) -> (Vec<String>, Vec<PullResult>) {
    let is_ignored = |file: &String| connection.relative_path(file).is_ok_and(|path| connection.is_ignored(&path));
    let (ignored, wanted): (Vec<String>, Vec<String>) = files.iter().cloned().partition(is_ignored);
    let skipped = ignored
        .into_iter()
        .map(|file| {
            let status = if connection.local_path(&file).is_file() { FileStatus::LocalOnly } else { FileStatus::MissingBoth };
            PullResult { file, status, downloaded: false, backed_up_to: None, note: IGNORED_NOTE.into() }
        })
        .collect();
    (wanted, skipped)
}

/// Same as `pull_files`, handing over each file's result as soon as it is done.
/// SSH checks every file in one `md5sum` first and downloads only the stale ones. SFTP/FTP download each file
/// once and compare it locally, so nothing travels twice. Downloads run in parallel. `on_done` returns false to
/// stop (cancel).
pub fn pull_files_each(connection: &Connection, files: &[String], mut on_done: impl FnMut(PullResult) -> bool) -> Result<()> {
    let backup_folder = connection.backup_root().join(&connection.name).join(timestamp_folder());
    let (files, skipped) = without_ignored(connection, files);
    for result in skipped {
        if !on_done(result) {
            return Ok(());
        }
    }
    if files.is_empty() {
        return Ok(());
    }
    let files = files.as_slice();
    let mut now_like_server = Vec::new();
    let finish = |result: PullResult| {
        if result.downloaded || result.status == FileStatus::Same {
            now_like_server.push(connection.local_path(&result.file));
        }
        on_done(result)
    };
    if connection.protocol_name() == "ssh" {
        let checks = check_files_with(connection, transport::open_kept(connection)?.as_ref(), files)?;
        in_parallel(
            connection,
            &checks,
            |transport, check| {
                let file = check.file.clone();
                pull_checked(connection, transport, &backup_folder, check.clone()).unwrap_or_else(|error| PullResult { file, ..failed_pull(&error) })
            },
            finish,
        )?;
    } else {
        in_parallel(
            connection,
            files,
            |transport, file| pull_by_download(connection, transport, &backup_folder, file).unwrap_or_else(|error| PullResult { file: file.clone(), ..failed_pull(&error) }),
            finish,
        )?;
    }
    crate::git_checkpoints::record_server_copies(&connection.local_root, &now_like_server, &format!("pulled {} file(s)", now_like_server.len()));
    Ok(())
}

fn failed_pull(error: &anyhow::Error) -> PullResult {
    PullResult { file: String::new(), status: FileStatus::MissingBoth, downloaded: false, backed_up_to: None, note: format!("FAILED: {error:#}") }
}

fn back_up_local(connection: &Connection, backup_folder: &Path, file: &str) -> Result<Option<PathBuf>> {
    let local = connection.local_path(file);
    if !local.is_file() {
        return Ok(None);
    }
    let target = backup_folder.join(connection.relative_path(file)?);
    copy_with_folders(&local, &target)?;
    Ok(Some(target))
}

fn pull_checked(connection: &Connection, transport: &dyn Transport, backup_folder: &Path, check: FileCheck) -> Result<PullResult> {
    let local = connection.local_path(&check.file);
    let mut result = PullResult { file: check.file.clone(), status: check.status, downloaded: false, backed_up_to: None, note: String::new() };
    match check.status {
        FileStatus::Same => result.note = "already up to date".into(),
        FileStatus::LocalOnly => result.note = "not on the server; local file left as it is".into(),
        FileStatus::MissingBoth => result.note = "missing locally and on the server".into(),
        FileStatus::Modified | FileStatus::RemoteOnly => {
            result.backed_up_to = back_up_local(connection, backup_folder, &check.file)?;
            download(transport, &check.remote_path, &local)?;
            if let Some(hash) = local_md5(&local) {
                seen::remember(connection, &[(check.remote_path.clone(), hash)]);
            }
            result.downloaded = true;
            result.note = if check.status == FileStatus::Modified { "server version differed; downloaded".into() } else { "was missing locally; downloaded".into() };
        }
    }
    Ok(result)
}

fn pull_by_download(connection: &Connection, transport: &dyn Transport, backup_folder: &Path, file: &str) -> Result<PullResult> {
    let remote_path = connection.remote_path(file)?;
    let local = connection.local_path(file);
    let local_hash = local_md5(&local);
    let Ok(bytes) = transport.read_file(&remote_path) else {
        let status = if local_hash.is_some() { FileStatus::LocalOnly } else { FileStatus::MissingBoth };
        let note = if local_hash.is_some() { "not on the server; local file left as it is" } else { "missing locally and on the server" };
        return Ok(PullResult { file: file.to_string(), status, downloaded: false, backed_up_to: None, note: note.into() });
    };
    let server_hash = md5_hex(&bytes);
    seen::remember(connection, &[(remote_path, server_hash.clone())]);
    if local_hash.as_ref() == Some(&server_hash) {
        return Ok(PullResult { file: file.to_string(), status: FileStatus::Same, downloaded: false, backed_up_to: None, note: "already up to date".into() });
    }
    let status = if local_hash.is_some() { FileStatus::Modified } else { FileStatus::RemoteOnly };
    let backed_up_to = back_up_local(connection, backup_folder, file)?;
    if let Some(parent) = local.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(&local, bytes)?;
    let note = if status == FileStatus::Modified { "server version differed; downloaded" } else { "was missing locally; downloaded" };
    Ok(PullResult { file: file.to_string(), status, downloaded: true, backed_up_to, note: note.into() })
}

/// Every file the server has under one project folder (relative to the project, `/`), minus the ignore list.
/// SSH runs one `find`; SFTP and FTP walk the folders.
pub fn server_files_under(connection: &Connection, folder: &str) -> Result<Vec<String>> {
    let transport = transport::open(connection)?;
    let relative_folder = connection.relative_path(folder)?.replace('\\', "/");
    let remote_root = connection.remote_root.trim_end_matches('/');
    let files: Vec<String> = if transport.has_shell() {
        let command = format!("cd {} && find {} -type f", shell_quote(remote_root), shell_quote(&relative_folder));
        let (ok, stdout, stderr) = transport.run(&command, None)?;
        if !ok && stdout.is_empty() {
            bail!("{relative_folder} not found on the server: {}", stderr.trim());
        }
        String::from_utf8_lossy(&stdout).lines().map(|line| line.trim().trim_start_matches("./").to_string()).filter(|line| !line.is_empty()).collect()
    } else {
        let skip = |path: &str| connection.is_ignored(&format!("{relative_folder}/{path}"));
        transport::walk_files(transport.as_ref(), &format!("{remote_root}/{relative_folder}"), &skip).into_iter().map(|(path, _)| format!("{relative_folder}/{path}")).collect()
    };
    Ok(files.into_iter().filter(|file| !connection.is_ignored(file)).collect())
}

/// Brings a whole folder down: every server file under it, same safety as `pull_files` (local copies backed up).
pub fn pull_folder(connection: &Connection, folder: &str) -> Result<Vec<PullResult>> {
    let files = server_files_under(connection, folder)?;
    if files.is_empty() {
        return Ok(Vec::new());
    }
    pull_files(connection, &files)
}

/// Unified diff, server copy → local copy. Downloads nothing into the project.
pub fn diff_file(connection: &Connection, file: &str) -> Result<String> {
    let remote_path = connection.remote_path(file)?;
    let transport = transport::open(connection)?;
    let temporary = std::env::temp_dir().join(format!("mirai-diff-{}-{}", std::process::id(), Path::new(file).file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default()));
    let server_text = match download(transport.as_ref(), &remote_path, &temporary) {
        Ok(()) => std::fs::read_to_string(&temporary).unwrap_or_default(),
        Err(_) => String::new(),
    };
    let _ = std::fs::remove_file(&temporary);
    let local_text = std::fs::read_to_string(connection.local_path(file)).unwrap_or_default();
    Ok(unified_diff(&server_text, &local_text, &format!("server/{file}"), &format!("local/{file}")))
}

/// The server copy's text (empty when the file is not on the server). Writes nothing to disk.
pub fn server_text(connection: &Connection, file: &str) -> Result<String> {
    let remote_path = connection.remote_path(file)?;
    let transport = transport::open(connection)?;
    let bytes = transport.read_file(&remote_path).unwrap_or_default();
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

pub fn unified_diff(old_text: &str, new_text: &str, old_name: &str, new_name: &str) -> String {
    similar::TextDiff::from_lines(old_text, new_text).unified_diff().context_radius(3).header(old_name, new_name).to_string()
}

/// For the window's Upload button only. Backs up each server copy, uploads, matches ownership to the
/// project root (SSH only), and checks the md5 that landed.
pub fn upload_files(connection: &Connection, files: &[String]) -> Result<Vec<UploadResult>> {
    let mut results = Vec::new();
    upload_files_each(connection, files, false, |result| results.push(result))?;
    Ok(results)
}

/// Same as `upload_files`, handing over each file's result as soon as it is done. Files go in parallel.
/// A file that fails is reported and the next one still goes.
/// `force`: skip the server-change checks (the user chose Force upload). The server copy is backed up either way.
pub fn upload_files_each(connection: &Connection, files: &[String], force: bool, mut on_done: impl FnMut(UploadResult)) -> Result<()> {
    let server_backup_folder = connection.backup_root().join(&connection.name).join("_server").join(timestamp_folder());
    let mut uploaded = Vec::new();
    in_parallel(
        connection,
        files,
        |transport, file| {
            upload_one(connection, transport, &server_backup_folder, file, force)
                .unwrap_or_else(|error| UploadResult { file: file.clone(), uploaded: false, server_backup: None, note: format!("FAILED: {error:#}") })
        },
        |result| {
            if result.uploaded {
                uploaded.push(connection.local_path(&result.file));
            }
            on_done(result);
            true
        },
    )?;
    crate::git_checkpoints::record_server_copies(&connection.local_root, &uploaded, &format!("uploaded {} file(s)", uploaded.len()));
    Ok(())
}

fn upload_one(connection: &Connection, transport: &dyn Transport, server_backup_folder: &Path, file: &str, force: bool) -> Result<UploadResult> {
    let remote_root = connection.remote_root.trim_end_matches('/').to_string();
    let local = connection.local_path(file);
    let mut result = UploadResult { file: file.to_string(), uploaded: false, server_backup: None, note: String::new() };
    if !local.is_file() {
        result.note = "no local file; skipped".into();
        return Ok(result);
    }
    if connection.is_ignored(&connection.relative_path(file)?) {
        result.note = IGNORED_NOTE.into();
        return Ok(result);
    }
    let remote_path = connection.remote_path(file)?;
    let bytes = std::fs::read(&local)?;
    let local_hash = md5_hex(&bytes);
    // One read gives the server's md5 now AND the backup copy (it used to be an md5 call plus a second download).
    // A read that fails is either a new file or a real error: md5 tells them apart, as before.
    let server_copy = transport.read_file(&remote_path).ok();
    let server_now = match &server_copy {
        Some(server_bytes) => Some(md5_hex(server_bytes)),
        None => transport.md5(std::slice::from_ref(&remote_path))?.remove(&remote_path),
    };
    if server_now.as_ref() == Some(&local_hash) && !force {
        seen::remember(connection, &[(remote_path.clone(), local_hash.clone())]);
        crate::upload_list::remember_uploaded(&local, &local_hash);
        result.uploaded = true;
        result.note = "server already has these bytes; nothing sent".into();
        return Ok(result);
    }
    // Mirai's own record first; else the file's last server checkpoint in git (pulled with another tool, say).
    let last_seen = seen::last_seen(connection, &remote_path).or_else(|| crate::git_checkpoints::server_baseline(&local).map(|bytes| md5_hex(&bytes)));
    if let Some(blocker) = seen::upload_blocker(last_seen.as_ref(), server_now.as_ref(), Some(&local_hash), force) {
        result.note = blocker.into();
        return Ok(result);
    }
    if let Some(server_bytes) = &server_copy {
        let backup_target = server_backup_folder.join(connection.relative_path(file)?);
        let saved = backup_target.parent().map_or(Ok(()), std::fs::create_dir_all).and_then(|()| std::fs::write(&backup_target, server_bytes));
        if saved.is_ok() {
            result.server_backup = Some(backup_target);
        }
    }
    let remote_folder = remote_path.rsplit_once('/').map(|(folder, _)| folder.to_string()).unwrap_or_else(|| remote_root.clone());
    let landed = transport::put_file(transport, &remote_path, &remote_folder, &bytes, &remote_root, &owned_paths(&remote_path, &remote_folder, &remote_root))?;
    let owner_set = landed.owner;
    result.uploaded = landed.md5.as_ref() == Some(&local_hash);
    if result.uploaded {
        seen::remember(connection, &[(remote_path.clone(), local_hash.clone())]);
        crate::upload_list::remember_uploaded(&local, &local_hash);
    }
    result.note = match (result.uploaded, owner_set) {
        (true, Ok(())) => "uploaded and verified".into(),
        (true, Err(error)) => format!("uploaded and verified, but the file owner could not be set: {error:#}"),
        (false, _) => "VERIFY FAILED: server copy does not match".into(),
    };
    Ok(result)
}

/// The uploaded file plus every new folder between it and the project root.
fn owned_paths(remote_path: &str, remote_folder: &str, remote_root: &str) -> Vec<String> {
    let mut owned = vec![remote_path.to_string()];
    let mut folder = remote_folder.to_string();
    while folder.len() > remote_root.len() && folder.starts_with(remote_root) {
        owned.push(folder.clone());
        folder = folder.rsplit_once('/').map(|(parent, _)| parent.to_string()).unwrap_or_default();
    }
    owned
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn md5sum_output_is_parsed() {
        let output = "d41d8cd98f00b204e9800998ecf8427e  /home/a b/x.php\nnot a line\n";
        let hashes = parse_md5sum(output);
        assert_eq!(hashes.get("/home/a b/x.php").map(String::as_str), Some("d41d8cd98f00b204e9800998ecf8427e"));
        assert_eq!(hashes.len(), 1);
    }

    #[test]
    fn quotes_survive_single_quotes() {
        assert_eq!(shell_quote("/a/it's.php"), "'/a/it'\\''s.php'");
    }

    #[test]
    fn statuses() {
        let (one, two) = ("a".to_string(), "b".to_string());
        assert_eq!(classify(Some(&one), Some(&one)), FileStatus::Same);
        assert_eq!(classify(Some(&one), Some(&two)), FileStatus::Modified);
        assert_eq!(classify(None, Some(&two)), FileStatus::RemoteOnly);
        assert_eq!(classify(Some(&one), None), FileStatus::LocalOnly);
        assert_eq!(classify(None, None), FileStatus::MissingBoth);
    }

    #[test]
    fn diff_shows_changes() {
        let diff = unified_diff("a\nb\n", "a\nc\n", "server/x", "local/x");
        assert!(diff.contains("-b") && diff.contains("+c"));
    }

    #[test]
    fn owned_paths_stop_at_the_root() {
        let owned = owned_paths("/r/a/b/x.php", "/r/a/b", "/r");
        assert_eq!(owned, vec!["/r/a/b/x.php", "/r/a/b", "/r/a"]);
    }
}
