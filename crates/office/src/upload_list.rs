//! What waits to go up to the server. Two sources:
//! - files the threads changed (no server call): a file stays listed until its current bytes were uploaded;
//! - a full compare of the whole project with the server (one `find | md5sum` over SSH), only on request.
//! Agents can also queue files. Builds lists only; upload stays a window button.

use anyhow::Result;
use serde_json::{Map, Value, json};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

use crate::Connection;
use crate::remote::{FileCheck, FileStatus, local_md5, parse_md5sum, shell_quote};
use crate::transport;

const SKIPPED_FOLDERS: [&str; 5] = [".git", "node_modules", "vendor", ".vscode", ".idea"];

fn read_json(path: &Path) -> Value {
    std::fs::read_to_string(path).ok().and_then(|text| serde_json::from_str(&text).ok()).unwrap_or_else(|| json!({}))
}

fn write_json(path: &Path, value: &Value) -> Result<()> {
    let temporary = path.with_extension("json.tmp");
    std::fs::write(&temporary, serde_json::to_vec_pretty(value)?)?;
    std::fs::rename(temporary, path)?;
    Ok(())
}

fn path_key(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/").to_lowercase()
}

fn uploaded_file() -> PathBuf {
    paths::mirai_dir().join("uploaded.json")
}

/// Called after a verified upload: these bytes of this file are on the server now.
pub fn remember_uploaded(local: &Path, md5: &str) {
    // Parallel uploads finish at the same time: one read-change-save at a time, so none is lost.
    static UPLOADED_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _guard = UPLOADED_LOCK.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let mut uploaded = read_json(&uploaded_file());
    uploaded[path_key(local)] = json!(md5);
    let _ = write_json(&uploaded_file(), &uploaded);
}

/// True unless the file's current bytes are the ones Mirai last uploaded.
pub fn changed_since_upload(local: &Path) -> bool {
    let project = local.parent().map(|folder| folder.to_string_lossy().into_owned()).unwrap_or_default();
    if crate::git_checkpoints::is_on(&project) {
        if let Some(differs) = crate::git_checkpoints::differs_from_server_baseline(local) {
            return differs;
        }
    }
    let Some(current) = local_md5(local) else { return false };
    read_json(&uploaded_file()).get(path_key(local)).and_then(Value::as_str) != Some(current.as_str())
}

fn queue_file() -> PathBuf {
    paths::mirai_dir().join("upload_queue.json")
}

fn queued_in(queue: &Value, local_root: &str) -> Vec<String> {
    queue.get(local_root).and_then(Value::as_array).map(|files| files.iter().filter_map(|file| file.as_str().map(String::from)).collect()).unwrap_or_default()
}

/// Files agents queued for this project that still differ from the last upload, as absolute paths.
pub fn queued(connection: &Connection) -> Vec<PathBuf> {
    queued_in(&read_json(&queue_file()), &connection.local_root).iter().map(|file| connection.local_path(file)).filter(|path| changed_since_upload(path)).collect()
}

/// Adds files (relative or absolute inside the project) to the project's queue. Returns the queue.
pub fn queue_add(connection: &Connection, files: &[String]) -> Result<Vec<String>> {
    let mut queue = read_json(&queue_file());
    let mut list = queued_in(&queue, &connection.local_root);
    for file in files {
        let relative = connection.relative_path(file)?.replace('\\', "/");
        if !list.contains(&relative) {
            list.push(relative);
        }
    }
    queue[connection.local_root.as_str()] = json!(list);
    write_json(&queue_file(), &queue)?;
    Ok(list)
}

fn keep_local_file() -> PathBuf {
    paths::mirai_dir().join("keep_local.json")
}

fn kept_local_in(store: &Value, local_root: &str) -> Vec<String> {
    queued_in(store, local_root)
}

/// Never list this file or folder (relative or absolute inside the project) for upload again.
pub fn keep_local(connection: &Connection, path: &str) -> Result<()> {
    let relative = connection.relative_path(path)?.replace('\\', "/");
    let mut store = read_json(&keep_local_file());
    let mut list = kept_local_in(&store, &connection.local_root);
    if !list.contains(&relative) {
        list.push(relative);
    }
    store[connection.local_root.as_str()] = json!(list);
    write_json(&keep_local_file(), &store)
}

fn is_under(relative: &str, kept: &str) -> bool {
    let relative = relative.to_lowercase();
    let kept = kept.to_lowercase();
    relative == kept || relative.starts_with(&format!("{kept}/"))
}

/// Drops the files the user marked "keep local" for this project.
pub fn without_kept_local(connection: &Connection, files: Vec<PathBuf>) -> Vec<PathBuf> {
    let kept = kept_local_in(&read_json(&keep_local_file()), &connection.local_root);
    if kept.is_empty() {
        return files;
    }
    files
        .into_iter()
        .filter(|path| {
            let relative = connection.relative_path(&path.to_string_lossy()).map(|relative| relative.replace('\\', "/")).unwrap_or_default();
            !kept.iter().any(|entry| is_under(&relative, entry))
        })
        .collect()
}

/// Every file under `root` except skipped folders, relative with `/`.
fn all_files(root: &Path) -> Vec<String> {
    let mut found = Vec::new();
    collect_files(root, root, &mut found);
    found
}

fn collect_files(root: &Path, folder: &Path, found: &mut Vec<String>) {
    let Ok(children) = std::fs::read_dir(folder) else { return };
    for child in children.flatten() {
        let Ok(kind) = child.file_type() else { continue };
        let path = child.path();
        if kind.is_dir() {
            if !SKIPPED_FOLDERS.contains(&child.file_name().to_string_lossy().as_ref()) {
                collect_files(root, &path, found);
            }
        } else if kind.is_file() {
            if let Ok(relative) = path.strip_prefix(root) {
                found.push(relative.to_string_lossy().replace('\\', "/"));
            }
        }
    }
}

fn whole_tree_command(remote_root: &str) -> String {
    let prunes = SKIPPED_FOLDERS.iter().map(|name| format!("-name {}", shell_quote(name))).collect::<Vec<_>>().join(" -o ");
    format!("cd {} && find . \\( {prunes} \\) -prune -o -type f -print0 | xargs -0 md5sum 2>/dev/null", shell_quote(remote_root))
}

/// The whole project against the server: files that differ or exist only locally. Ignore list honoured.
/// SSH: one `find | md5sum`. SFTP/FTP: walk the server for sizes (like the VS Code SFTP extension); a different
/// size is a change at once, and only same-size files are downloaded to compare their md5.
pub fn compare_whole_project(connection: &Connection) -> Result<Vec<FileCheck>> {
    let transport = transport::open(connection)?;
    let remote_root = connection.remote_root.trim_end_matches('/').to_string();
    let local_files: Vec<String> = all_files(Path::new(&connection.local_root)).into_iter().filter(|file| !connection.is_ignored(file)).collect();
    let checks = if transport.has_shell() {
        let (_, stdout, _) = transport.run(&whole_tree_command(&remote_root), None)?;
        let server: HashMap<String, String> = parse_md5sum(&String::from_utf8_lossy(&stdout)).into_iter().map(|(path, hash)| (path.trim_start_matches("./").to_string(), hash)).collect();
        local_files
            .into_iter()
            .filter_map(|file| {
                let local = local_md5(&connection.local_path(&file))?;
                let status = match server.get(&file) {
                    Some(hash) if *hash == local => return None,
                    Some(_) => FileStatus::Modified,
                    None => FileStatus::LocalOnly,
                };
                Some(FileCheck { remote_path: format!("{remote_root}/{file}"), file, status })
            })
            .collect()
    } else {
        let skip = |path: &str| connection.is_ignored(path) || SKIPPED_FOLDERS.contains(&path.rsplit('/').next().unwrap_or_default());
        let server_sizes: HashMap<String, u64> = transport::walk_files(transport.as_ref(), &remote_root, &skip).into_iter().collect();
        local_files
            .into_iter()
            .filter_map(|file| {
                let local_path = connection.local_path(&file);
                let local_size = std::fs::metadata(&local_path).ok()?.len();
                let remote_path = format!("{remote_root}/{file}");
                let status = match server_sizes.get(&file) {
                    None => FileStatus::LocalOnly,
                    Some(size) if *size != local_size => FileStatus::Modified,
                    Some(_) => {
                        let server_hash = transport.read_file(&remote_path).ok().map(|bytes| transport::md5_hex(&bytes));
                        if server_hash.is_some() && server_hash == local_md5(&local_path) {
                            return None;
                        }
                        FileStatus::Modified
                    }
                };
                Some(FileCheck { remote_path, file, status })
            })
            .collect()
    };
    Ok(checks)
}

/// For mirai-mcp: the lists as JSON.
pub fn groups_json(groups: &[(String, Vec<PathBuf>)]) -> Value {
    let mut map = Map::new();
    for (title, files) in groups {
        map.insert(title.clone(), json!(files));
    }
    Value::Object(map)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn queue_reads_only_its_project() {
        let queue = json!({ "F:/a": ["x.php"], "F:/b": ["y.php"] });
        assert_eq!(queued_in(&queue, "F:/a"), vec!["x.php"]);
        assert!(queued_in(&queue, "F:/c").is_empty());
    }

    #[test]
    fn kept_folder_covers_its_files_only() {
        assert!(is_under("_Memory/work/a.md", "_Memory"));
        assert!(is_under("_memory/a.md", "_Memory"));
        assert!(!is_under("_Memory2/a.md", "_Memory"));
        assert!(is_under("site/db.php", "site/db.php"));
    }

    #[test]
    fn all_files_skip_vendor() {
        let root = std::env::temp_dir().join(format!("mirai-upload-list-{}", std::process::id()));
        std::fs::create_dir_all(root.join("vendor")).unwrap();
        std::fs::create_dir_all(root.join("app")).unwrap();
        std::fs::write(root.join("vendor/lib.php"), "v").unwrap();
        std::fs::write(root.join("app/page.php"), "p").unwrap();
        let files = all_files(&root);
        std::fs::remove_dir_all(&root).unwrap();
        assert_eq!(files, vec!["app/page.php"]);
    }

    #[test]
    fn whole_tree_command_prunes_skipped_folders() {
        let command = whole_tree_command("/var/www/site");
        assert!(command.starts_with("cd '/var/www/site' && find ."));
        assert!(command.contains("-name 'vendor'"));
    }
}
