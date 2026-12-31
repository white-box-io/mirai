//! How file and command traffic reaches a server. Shell transports (ssh) only implement `run`; the file methods
//! default to shell commands. SFTP and FTP have no shell, so they override every file method.

use anyhow::{Result, bail};
use md5::{Digest, Md5};
use std::collections::HashMap;

use crate::Connection;
use crate::ftp_transport::Ftp;
use crate::key_ssh::KeySsh;
use crate::libssh_transport::{PasswordSsh, Sftp};
use crate::remote::{parse_md5sum, shell_quote};
use crate::site_owner::chown_script;

pub trait Transport {
    /// Runs one shell command: (exit ok, stdout, stderr). Only ssh-capable transports can.
    fn run(&self, _command: &str, _stdin: Option<&[u8]>) -> Result<(bool, Vec<u8>, String)> {
        bail!("this connector has no shell (SFTP/FTP). Use protocol SSH for server commands and database tools.")
    }

    fn has_shell(&self) -> bool {
        true
    }

    fn read_file(&self, remote_path: &str) -> Result<Vec<u8>> {
        let (ok, bytes, stderr) = self.run(&format!("cat {}", shell_quote(remote_path)), None)?;
        if !ok {
            bail!("could not read {remote_path} on the server: {stderr}");
        }
        Ok(bytes)
    }

    /// Writes to a temp name first, then moves into place (never half a file).
    fn write_file(&self, remote_path: &str, bytes: &[u8]) -> Result<()> {
        let temporary = format!("{remote_path}.mirai-upload");
        let command = format!("cat > {} && mv -f {} {}", shell_quote(&temporary), shell_quote(&temporary), shell_quote(remote_path));
        let (ok, _, stderr) = self.run(&command, Some(bytes))?;
        if !ok {
            bail!("upload failed: {stderr}");
        }
        Ok(())
    }

    /// remote path → md5. Missing files are left out.
    fn md5(&self, remote_paths: &[String]) -> Result<HashMap<String, String>> {
        let quoted: Vec<String> = remote_paths.iter().map(|path| shell_quote(path)).collect();
        let (_, stdout, _) = self.run(&format!("md5sum {} 2>/dev/null", quoted.join(" ")), None)?;
        Ok(parse_md5sum(&String::from_utf8_lossy(&stdout)))
    }

    fn mkdir_all(&self, remote_folder: &str) -> Result<()> {
        let (ok, _, stderr) = self.run(&format!("mkdir -p {}", shell_quote(remote_folder)), None)?;
        if !ok {
            bail!("could not create {remote_folder}: {stderr}");
        }
        Ok(())
    }

    /// Gives the paths the site's owner (see `site_owner`). Shell transports only; others do nothing.
    fn chown_like_root(&self, reference_root: &str, remote_paths: &[String]) -> Result<()> {
        let (ok, _, stderr) = self.run(&chown_script(reference_root, remote_paths), None)?;
        if !ok {
            bail!("{}", if stderr.is_empty() { "the server refused" } else { &stderr });
        }
        Ok(())
    }

    /// The files and folders directly inside `remote_folder`. Shell transports use `find`.
    fn list_folder(&self, remote_folder: &str) -> Result<Vec<RemoteEntry>> {
        let command = format!("find {} -mindepth 1 -maxdepth 1 -printf '%y %s %f\\n'", shell_quote(remote_folder));
        let (ok, stdout, stderr) = self.run(&command, None)?;
        if !ok && stdout.is_empty() {
            bail!("could not list {remote_folder}: {}", stderr.trim());
        }
        Ok(parse_find_listing(&String::from_utf8_lossy(&stdout)))
    }

    /// "Test connection": a short sentence on success.
    fn describe(&self) -> Result<String>;
}

/// One entry of a server folder listing.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct RemoteEntry {
    pub name: String,
    pub is_folder: bool,
    pub size: u64,
}

/// `find -printf '%y %s %f\n'` lines: type letter, size, name.
pub fn parse_find_listing(output: &str) -> Vec<RemoteEntry> {
    output
        .lines()
        .filter_map(|line| {
            let mut parts = line.splitn(3, ' ');
            let kind = parts.next()?;
            let size = parts.next()?.parse().unwrap_or(0);
            let name = parts.next()?.to_string();
            (!name.is_empty()).then(|| RemoteEntry { name, is_folder: kind == "d", size })
        })
        .collect()
}

pub fn md5_hex(bytes: &[u8]) -> String {
    format!("{:x}", Md5::digest(bytes))
}

/// What `put_file` left on the server.
pub struct Landed {
    /// md5 of the server copy right after the write (None when it could not be read).
    pub md5: Option<String>,
    /// Setting the site's owner (shell transports); Ok for SFTP/FTP, which have no owner step.
    pub owner: Result<()>,
}

const WRITTEN_MARK: &str = "mirai-written";
const OWNER_MARK: &str = "mirai-owner-ok";

/// Creates the folder, writes the file (temp name, then moved into place), gives it the site's owner and reads
/// back its md5. Shell transports do all of it in ONE command: with ssh.exe every command is a new login, so
/// this used to cost four logins per file. SFTP/FTP use their own file calls.
pub fn put_file(transport: &dyn Transport, remote_path: &str, remote_folder: &str, bytes: &[u8], owner_root: &str, owned_paths: &[String]) -> Result<Landed> {
    if !transport.has_shell() {
        transport.mkdir_all(remote_folder)?;
        transport.write_file(remote_path, bytes)?;
        let owner = transport.chown_like_root(owner_root, owned_paths);
        let md5 = transport.md5(&[remote_path.to_string()])?.remove(remote_path);
        return Ok(Landed { md5, owner });
    }
    let (path, temporary) = (shell_quote(remote_path), shell_quote(&format!("{remote_path}.mirai-upload")));
    let script = format!(
        "mkdir -p {folder} && cat > {temporary} && mv -f {temporary} {path} && echo {WRITTEN_MARK} || exit 1\nif ( {chown} ) >/dev/null; then echo {OWNER_MARK}; fi\nmd5sum {path} 2>/dev/null\n",
        folder = shell_quote(remote_folder),
        chown = chown_script(owner_root, owned_paths),
    );
    let (_, stdout, stderr) = transport.run(&script, Some(bytes))?;
    let stdout = String::from_utf8_lossy(&stdout);
    if !stdout.lines().any(|line| line.trim() == WRITTEN_MARK) {
        bail!("upload failed: {}", if stderr.is_empty() { "the server gave no reason" } else { &stderr });
    }
    let owner = if stdout.lines().any(|line| line.trim() == OWNER_MARK) {
        Ok(())
    } else {
        Err(anyhow::anyhow!("{}", if stderr.is_empty() { "the server refused" } else { &stderr }))
    };
    Ok(Landed { md5: parse_md5sum(&stdout).remove(remote_path), owner })
}

/// md5 of each path by reading it with `read` (for transports without a shell). Unreadable paths are left out.
pub fn md5_by_download(remote_paths: &[String], read: impl Fn(&str) -> Option<Vec<u8>>) -> HashMap<String, String> {
    remote_paths.iter().filter_map(|path| Some((path.clone(), md5_hex(&read(path)?)))).collect()
}

/// Folders a walk without a shell (SFTP/FTP) may open.
const MAX_FOLDERS_WALKED: usize = 5000;

/// Every file under `root` as (path relative to root, size), walking folder by folder like the VS Code SFTP
/// extension does. For transports without a shell. `skip` gets each relative path (folders and files).
pub fn walk_files(transport: &dyn Transport, root: &str, skip: &dyn Fn(&str) -> bool) -> Vec<(String, u64)> {
    let root = root.trim_end_matches('/');
    let mut files = Vec::new();
    let mut folders = std::collections::VecDeque::from([String::new()]);
    let mut walked = 0;
    while let Some(folder) = folders.pop_front() {
        walked += 1;
        if walked > MAX_FOLDERS_WALKED {
            break;
        }
        let remote_folder = if folder.is_empty() { root.to_string() } else { format!("{root}/{folder}") };
        let Ok(entries) = transport.list_folder(&remote_folder) else { continue };
        for RemoteEntry { name, is_folder, size } in entries {
            let path = if folder.is_empty() { name } else { format!("{folder}/{name}") };
            if skip(&path) {
                continue;
            }
            if is_folder {
                folders.push_back(path);
            } else {
                files.push((path, size));
            }
        }
    }
    files
}

/// `/a/b/c` → `/a`, `/a/b`, `/a/b/c`.
pub fn folder_chain(remote_folder: &str) -> Vec<String> {
    let mut chain = Vec::new();
    let mut current = String::new();
    for part in remote_folder.split('/').filter(|part| !part.is_empty()) {
        current = format!("{current}/{part}");
        chain.push(current.clone());
    }
    chain
}

/// The transport for this connection's protocol and login.
pub fn open(connection: &Connection) -> Result<Box<dyn Transport>> {
    if !connection.is_ready_for_ssh() {
        bail!(
            "{} has no complete server connection (connector with host, user and key or password; project remote root). Set it in Settings → Projects → Office server.",
            connection.name
        );
    }
    Ok(match (connection.protocol_name(), connection.uses_password()) {
        ("ftp", _) => Box::new(Ftp::connect(connection)?),
        ("sftp", _) => Box::new(Sftp::connect(connection)?),
        (_, true) => Box::new(PasswordSsh::connect(connection)?),
        (_, false) => Box::new(KeySsh::new(connection)?),
    })
}

/// A transport worth keeping open for many calls (the server browser). Key SSH logs in once through libssh2
/// instead of starting ssh.exe per command; a key libssh2 cannot read falls back to ssh.exe.
pub fn open_kept(connection: &Connection) -> Result<Box<dyn Transport + Send>> {
    if !connection.is_ready_for_ssh() {
        bail!("{} has no complete server connection. Set it in Settings → Projects → Office server.", connection.name);
    }
    Ok(match (connection.protocol_name(), connection.uses_password()) {
        ("ftp", _) => Box::new(Ftp::connect(connection)?),
        ("sftp", _) => Box::new(Sftp::connect(connection)?),
        (_, true) => Box::new(PasswordSsh::connect(connection)?),
        (_, false) if libssh2_refused_key(&connection.key_path) => Box::new(KeySsh::new(connection)?),
        (_, false) => match PasswordSsh::connect(connection) {
            Ok(session) => Box::new(session),
            Err(error) => {
                if format!("{error:#}").contains(KEY_LOGIN_FAILED) {
                    remember_libssh2_refused_key(&connection.key_path);
                }
                Box::new(KeySsh::new(connection)?)
            }
        },
    })
}

/// Part of libssh2's error when it cannot use a key (for example the OpenSSH key format on Windows' crypto).
pub(crate) const KEY_LOGIN_FAILED: &str = "login with the key failed";

/// Keys libssh2 could not log in with in this run of Mirai. They go straight to ssh.exe: trying libssh2 first
/// cost a whole extra handshake for every parallel worker of every upload.
static LIBSSH2_REFUSED_KEYS: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());

fn libssh2_refused_key(key_path: &str) -> bool {
    LIBSSH2_REFUSED_KEYS.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).iter().any(|refused| refused == key_path)
}

fn remember_libssh2_refused_key(key_path: &str) {
    let mut refused = LIBSSH2_REFUSED_KEYS.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    if !refused.iter().any(|known| known == key_path) {
        refused.push(key_path.to_string());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn md5_of_known_bytes() {
        assert_eq!(md5_hex(b""), "d41d8cd98f00b204e9800998ecf8427e");
        assert_eq!(md5_hex(b"abc"), "900150983cd24fb0d6963f7d28e17f72");
    }

    #[test]
    fn md5_by_download_skips_unreadable_files() {
        let paths = vec!["/a".to_string(), "/missing".to_string()];
        let hashes = md5_by_download(&paths, |path| (path == "/a").then(|| b"abc".to_vec()));
        assert_eq!(hashes.len(), 1);
        assert_eq!(hashes.get("/a").map(String::as_str), Some("900150983cd24fb0d6963f7d28e17f72"));
    }

    #[test]
    fn folder_chain_walks_down() {
        assert_eq!(folder_chain("/a/b/c"), vec!["/a", "/a/b", "/a/b/c"]);
        assert!(folder_chain("/").is_empty());
    }

    struct NoShell;
    impl Transport for NoShell {
        fn has_shell(&self) -> bool {
            false
        }
        fn describe(&self) -> Result<String> {
            Ok(String::new())
        }
    }

    struct FakeTree;
    impl Transport for FakeTree {
        fn has_shell(&self) -> bool {
            false
        }
        fn list_folder(&self, remote_folder: &str) -> Result<Vec<RemoteEntry>> {
            let entry = |name: &str, is_folder: bool, size: u64| RemoteEntry { name: name.into(), is_folder, size };
            Ok(match remote_folder {
                "/r" => vec![entry("a.php", false, 3), entry("lib", true, 0), entry(".git", true, 0)],
                "/r/lib" => vec![entry("b.php", false, 5)],
                "/r/.git" => vec![entry("HEAD", false, 1)],
                _ => Vec::new(),
            })
        }
        fn describe(&self) -> Result<String> {
            Ok(String::new())
        }
    }

    #[test]
    fn walk_lists_files_with_sizes_and_skips() {
        let mut files = walk_files(&FakeTree, "/r/", &|path| path == ".git");
        files.sort();
        assert_eq!(files, vec![("a.php".to_string(), 3), ("lib/b.php".to_string(), 5)]);
    }

    #[test]
    fn transport_without_shell_refuses_commands() {
        let error = NoShell.run("ls", None).unwrap_err().to_string();
        assert!(error.contains("no shell"));
    }
}
