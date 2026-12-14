//! The server file browser behind the file tree's server drawer: list one folder at a time over one kept
//! connection, and a name index of the project's code files for instant search. Read-only; downloading goes
//! through `remote::pull_files` / `pull_folder`.
//! The index is a plain text file per project (`~/.mirai/server_index/<name>.txt`, one path per line): search
//! only ever matches names, so the whole list in memory beats any database.

use anyhow::{Result, bail};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::SystemTime;

use crate::Connection;
use crate::remote::shell_quote;
use crate::transport::{self, Transport};

/// Folders the index never walks into (they hold thousands of files nobody looks for by name).
const SKIPPED_FOLDERS: [&str; 10] = [".git", "node_modules", "vendor", ".vscode", "uploads", "upload", "images", "cache", "backup", "logs"];
/// Pictures, media, archives, fonts and documents: hidden by "Code only" and left out of the index.
const MEDIA_EXTENSIONS: [&str; 36] = [
    "jpg", "jpeg", "png", "gif", "webp", "bmp", "ico", "svg", "tif", "tiff", "heic", "avif", "psd", "mp4", "mov", "avi", "mkv", "webm", "mp3", "wav", "ogg", "zip", "rar", "7z", "gz",
    "tar", "woff", "woff2", "ttf", "otf", "eot", "pdf", "doc", "docx", "xls", "xlsx",
];

/// A file or folder on the server, as a path relative to the project's remote root (`/`-separated).
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct ServerItem {
    pub path: String,
    pub is_folder: bool,
    pub size: u64,
}

/// One logged-in connection, shared by every listing while the drawer is open.
pub struct ServerSession {
    connection: Connection,
    transport: Mutex<Box<dyn Transport + Send>>,
}

pub fn connect(connection: &Connection) -> Result<Arc<ServerSession>> {
    Ok(Arc::new(ServerSession { connection: connection.clone(), transport: Mutex::new(transport::open_kept(connection)?) }))
}

pub fn is_media(path: &str) -> bool {
    let extension = path.rsplit_once('.').map(|(_, extension)| extension.to_lowercase()).unwrap_or_default();
    MEDIA_EXTENSIONS.contains(&extension.as_str())
}

fn remote_root(connection: &Connection) -> String {
    connection.remote_root.trim_end_matches('/').to_string()
}

fn join(folder: &str, name: &str) -> String {
    if folder.is_empty() { name.to_string() } else { format!("{folder}/{name}") }
}

impl ServerSession {
    fn with_transport<T>(&self, job: impl FnOnce(&dyn Transport) -> Result<T>) -> Result<T> {
        let transport = self.transport.lock().map_err(|_| anyhow::anyhow!("server connection is broken; close and reopen the drawer"))?;
        job(transport.as_ref())
    }

    /// What is directly inside `folder` (relative; "" is the project root), folders first, A to Z.
    pub fn list(&self, folder: &str) -> Result<Vec<ServerItem>> {
        let folder = folder.trim_matches('/');
        let remote_folder = join(&remote_root(&self.connection), folder);
        let entries = self.with_transport(|transport| transport.list_folder(&remote_folder))?;
        let mut items: Vec<ServerItem> = entries.into_iter().map(|entry| ServerItem { path: join(folder, &entry.name), is_folder: entry.is_folder, size: entry.size }).collect();
        items.sort_by_key(|item| (!item.is_folder, item.path.to_lowercase()));
        Ok(items)
    }

    /// Every code file's path in the project (heavy folders and media left out), then saved to disk.
    pub fn build_index(&self) -> Result<Vec<String>> {
        let root = remote_root(&self.connection);
        let mut files = self.with_transport(|transport| if transport.has_shell() { index_by_shell(transport, &root) } else { index_by_walking(transport, &root) })?;
        files.retain(|path| !is_media(path));
        files.sort_by_key(|path| path.to_lowercase());
        save_index(&self.connection, &files)?;
        Ok(files)
    }
}

fn index_by_shell(transport: &dyn Transport, root: &str) -> Result<Vec<String>> {
    let prunes = SKIPPED_FOLDERS.iter().map(|name| format!("-name {}", shell_quote(name))).collect::<Vec<_>>().join(" -o ");
    let media = MEDIA_EXTENSIONS.iter().map(|extension| format!("-iname '*.{extension}'")).collect::<Vec<_>>().join(" -o ");
    let command = format!("cd {} && find . \\( {prunes} \\) -prune -o -type f ! \\( {media} \\) -printf '%P\\n'", shell_quote(root));
    let (ok, stdout, stderr) = transport.run(&command, None)?;
    if !ok && stdout.is_empty() {
        bail!("indexing failed: {}", stderr.trim());
    }
    Ok(String::from_utf8_lossy(&stdout).lines().filter(|line| !line.is_empty()).map(String::from).collect())
}

fn index_by_walking(transport: &dyn Transport, root: &str) -> Result<Vec<String>> {
    let skip = |path: &str| SKIPPED_FOLDERS.contains(&path.rsplit('/').next().unwrap_or_default());
    Ok(transport::walk_files(transport, root, &skip).into_iter().map(|(path, _)| path).collect())
}

fn index_file(connection: &Connection) -> PathBuf {
    let safe_name: String = connection.name.chars().map(|character| if character.is_ascii_alphanumeric() || character == '-' { character } else { '_' }).collect();
    paths::mirai_dir().join("server_index").join(format!("{safe_name}.txt"))
}

fn save_index(connection: &Connection, files: &[String]) -> Result<()> {
    let file = index_file(connection);
    if let Some(folder) = file.parent() {
        std::fs::create_dir_all(folder)?;
    }
    let temporary = file.with_extension("txt.tmp");
    std::fs::write(&temporary, files.join("\n"))?;
    std::fs::rename(temporary, file)?;
    Ok(())
}

/// The saved index and when it was built, if there is one.
pub fn load_index(connection: &Connection) -> Option<(Vec<String>, SystemTime)> {
    let file = index_file(connection);
    let built = std::fs::metadata(&file).and_then(|meta| meta.modified()).ok()?;
    let text = std::fs::read_to_string(file).ok()?;
    Some((text.lines().filter(|line| !line.is_empty()).map(String::from).collect(), built))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn media_is_told_apart_from_code() {
        assert!(is_media("uploads/Photo.JPG"));
        assert!(is_media("fonts/a.woff2"));
        assert!(!is_media("api/login.php"));
        assert!(!is_media("README"));
    }

    #[test]
    fn join_handles_the_root() {
        assert_eq!(join("", "a.php"), "a.php");
        assert_eq!(join("css", "a.css"), "css/a.css");
    }
}
