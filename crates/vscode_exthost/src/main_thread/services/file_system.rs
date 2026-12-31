//! `MainThreadFileSystem`: file systems extensions provide (`workspace.registerFileSystemProvider`, such as a
//! remote or a virtual scheme) and `workspace.fs` calls the host sends here. A call on a scheme an extension
//! provides goes to that extension's provider; a `file:` call is done on disk.

use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use serde_json::{Value, json};

#[cfg(test)]
use super::buffer_value;
use super::{json_arg, passed_on, str_arg, u32_arg};
use crate::main_thread::workspace_edit::uri_path;
use crate::main_thread::{Handled, error};
use crate::rpc::{Arg, Reply};
use crate::session::Session;

/// One `registerFileSystemProvider`.
#[derive(Debug, Clone, PartialEq)]
pub struct FileSystemProvider {
    pub scheme: String,
    /// `FileSystemProviderCapabilities` bits.
    pub capabilities: u64,
    /// The provider gave a read-only message: files of its scheme can't be written.
    pub readonly: bool,
}

/// files.ts `FileType`.
const FILE: u64 = 1;
const DIRECTORY: u64 = 2;
const SYMBOLIC_LINK: u64 = 64;

/// files.ts `FileSystemProviderErrorCode` names the host turns into `FileSystemError`s.
const NOT_FOUND: &str = "EntryNotFound";
const EXISTS: &str = "EntryExists";
const NOT_A_DIRECTORY: &str = "EntryNotADirectory";
const IS_A_DIRECTORY: &str = "EntryIsADirectory";
const NO_PERMISSIONS: &str = "NoPermissions";
const UNAVAILABLE: &str = "Unavailable";

impl Session {
    pub(super) fn handle_file_system(&mut self, req: u32, method: &str, args: &[Arg]) -> Option<Handled> {
        let empty = Some(Handled::Reply(Reply::Empty));
        match method {
            "$registerFileSystemProvider" => {
                let provider = FileSystemProvider {
                    scheme: str_arg(args, 1),
                    capabilities: json_arg(args, 2).as_u64().unwrap_or_default(),
                    readonly: !json_arg(args, 3).is_null(),
                };
                let handle = u32_arg(args, 0);
                self.change_services(|services| drop(services.file_systems.insert(handle, provider)));
                empty
            }
            "$unregisterProvider" => {
                let handle = u32_arg(args, 0);
                self.change_services(|services| drop(services.file_systems.remove(&handle)));
                empty
            }
            // Mirai's editor watches files on disk itself; a provider's own change events have no reader yet.
            "$onFileSystemChange" => empty,
            // fileService.activateProvider: the answer waits until `onFileSystem:<scheme>` extensions are active.
            "$ensureActivation" => {
                let event = format!("onFileSystem:{}", str_arg(args, 0));
                Some(self.relay(req, "ExtHostExtensionService", "$activateByEvent", vec![json!(event), json!(0)]))
            }
            "$stat" | "$readdir" | "$readFile" | "$writeFile" | "$rename" | "$copy" | "$mkdir" | "$delete" => Some(self.consume(req, method, args)),
            _ => None,
        }
    }

    /// A `workspace.fs` call: to the provider of the uri's scheme, else on disk for `file:`.
    fn consume(&mut self, req: u32, method: &str, args: &[Arg]) -> Handled {
        let scheme = json_arg(args, 0)["scheme"].as_str().unwrap_or_default().to_owned();
        let provider = self.main.shared.lock().unwrap().services.file_system_for(&scheme);
        if let Some(handle) = provider {
            return self.relay(req, "ExtHostFileSystem", method, provider_args(handle, method, args));
        }
        if scheme != "file" {
            return Handled::Error(error(UNAVAILABLE, &format!("No file system is registered for the scheme '{scheme}'")));
        }
        match on_disk(method, args) {
            Ok(reply) => Handled::Reply(reply),
            Err(failure) => Handled::Error(failure),
        }
    }
}

/// The provider's arguments for main-thread call `method`: its handle first, then the call's own arguments;
/// `$writeFile` also gets the write options the workbench gives a plain write.
fn provider_args(handle: u32, method: &str, args: &[Arg]) -> Vec<Value> {
    let mut out = vec![json!(handle)];
    out.extend((0..args.len()).map(|index| passed_on(args, index)));
    if method == "$writeFile" {
        out.truncate(3);
        out.push(json!({ "create": true, "overwrite": true, "unlock": false, "atomic": false }));
    }
    out
}

/// A `file:` call done on disk: the answer, or a `FileSystemError`-style error.
fn on_disk(method: &str, args: &[Arg]) -> Result<Reply, Value> {
    let path = |index: usize| uri_path(&json_arg(args, index)).ok_or_else(|| error(NOT_FOUND, "not a file uri"));
    let overwrite = |index: usize| json_arg(args, index)["overwrite"] == true;
    match method {
        "$stat" => stat(&path(0)?).map(Reply::Json),
        "$readdir" => read_dir(&path(0)?).map(Reply::Json),
        "$readFile" => {
            let file = path(0)?;
            std::fs::read(&file).map(Reply::Buffer).map_err(|failure| io_error(&failure, &file))
        }
        "$writeFile" => {
            let file = path(0)?;
            let bytes = match args.get(1) {
                Some(Arg::Buffer(bytes)) => bytes.clone(),
                _ => Vec::new(),
            };
            if let Some(parent) = file.parent() {
                std::fs::create_dir_all(parent).map_err(|failure| io_error(&failure, parent))?;
            }
            std::fs::write(&file, bytes).map(|()| Reply::Empty).map_err(|failure| io_error(&failure, &file))
        }
        "$mkdir" => {
            let folder = path(0)?;
            std::fs::create_dir_all(&folder).map(|()| Reply::Empty).map_err(|failure| io_error(&failure, &folder))
        }
        "$delete" => {
            let target = path(0)?;
            let recursive = json_arg(args, 1)["recursive"] == true;
            let result = match std::fs::symlink_metadata(&target) {
                Ok(meta) if meta.is_dir() && recursive => std::fs::remove_dir_all(&target),
                Ok(meta) if meta.is_dir() => std::fs::remove_dir(&target),
                Ok(_) => std::fs::remove_file(&target),
                Err(failure) => Err(failure),
            };
            result.map(|()| Reply::Empty).map_err(|failure| io_error(&failure, &target))
        }
        "$rename" | "$copy" => {
            let (from, to) = (path(0)?, path(1)?);
            if to.exists() && !overwrite(2) {
                return Err(error(EXISTS, &format!("{} already exists", to.display())));
            }
            if let Some(parent) = to.parent() {
                std::fs::create_dir_all(parent).map_err(|failure| io_error(&failure, parent))?;
            }
            let result = if method == "$rename" { std::fs::rename(&from, &to) } else { copy_all(&from, &to) };
            result.map(|()| Reply::Empty).map_err(|failure| io_error(&failure, &from))
        }
        _ => Err(error(UNAVAILABLE, method)),
    }
}

/// files.ts `IStat`.
fn stat(path: &Path) -> Result<Value, Value> {
    let link = std::fs::symlink_metadata(path).map_err(|failure| io_error(&failure, path))?;
    // A link reports the type of what it points to, plus the link bit.
    let meta = if link.file_type().is_symlink() { std::fs::metadata(path).unwrap_or_else(|_| link.clone()) } else { link.clone() };
    let millis = |time: std::io::Result<std::time::SystemTime>| time.ok().and_then(|time| time.duration_since(UNIX_EPOCH).ok()).map_or(0, |since| since.as_millis() as u64);
    let permissions = if meta.permissions().readonly() { json!(1) } else { Value::Null };
    Ok(json!({ "type": file_type(&meta, link.file_type().is_symlink()), "ctime": millis(meta.created()), "mtime": millis(meta.modified()), "size": meta.len(), "permissions": permissions }))
}

fn file_type(meta: &std::fs::Metadata, link: bool) -> u64 {
    let kind = if meta.is_dir() {
        DIRECTORY
    } else if meta.is_file() {
        FILE
    } else {
        0
    };
    if link { kind | SYMBOLIC_LINK } else { kind }
}

/// `[name, FileType][]`.
fn read_dir(path: &Path) -> Result<Value, Value> {
    if !path.is_dir() {
        return Err(if path.exists() { error(NOT_A_DIRECTORY, &path.display().to_string()) } else { error(NOT_FOUND, &path.display().to_string()) });
    }
    let entries = std::fs::read_dir(path).map_err(|failure| io_error(&failure, path))?;
    let mut out = Vec::new();
    for entry in entries.flatten() {
        let link = entry.file_type().is_ok_and(|kind| kind.is_symlink());
        let kind = std::fs::metadata(entry.path()).map(|meta| file_type(&meta, link)).unwrap_or(if link { SYMBOLIC_LINK } else { 0 });
        out.push(json!([entry.file_name().to_string_lossy(), kind]));
    }
    Ok(Value::Array(out))
}

/// Copies a file, or a folder with everything in it.
fn copy_all(from: &Path, to: &Path) -> std::io::Result<()> {
    if !from.is_dir() {
        return std::fs::copy(from, to).map(drop);
    }
    std::fs::create_dir_all(to)?;
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        let target: PathBuf = to.join(entry.file_name());
        copy_all(&entry.path(), &target)?;
    }
    Ok(())
}

fn io_error(failure: &std::io::Error, path: &Path) -> Value {
    use std::io::ErrorKind;
    let name = match failure.kind() {
        ErrorKind::NotFound => NOT_FOUND,
        ErrorKind::AlreadyExists => EXISTS,
        ErrorKind::PermissionDenied => NO_PERMISSIONS,
        ErrorKind::IsADirectory => IS_A_DIRECTORY,
        ErrorKind::NotADirectory => NOT_A_DIRECTORY,
        _ => UNAVAILABLE,
    };
    error(name, &format!("{}: {failure}", path.display()))
}

/// For tests: a buffer argument the way the host sends one.
#[cfg(test)]
fn buffer_arg(bytes: &[u8]) -> Arg {
    Arg::from_value(buffer_value(bytes))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file_uri(path: &Path) -> Value {
        let text = path.to_string_lossy().replace('\\', "/");
        let text = if text.starts_with('/') { text } else { format!("/{text}") };
        json!({ "scheme": "file", "authority": "", "path": text })
    }

    #[test]
    fn provider_calls_get_the_handle_first() {
        let args = vec![Arg::Json(json!({ "scheme": "mule", "path": "/a" })), buffer_arg(b"hi")];
        let out = provider_args(3, "$writeFile", &args);
        assert_eq!(out[0], json!(3));
        assert_eq!(out[1]["scheme"], "mule");
        assert_eq!(out[2], buffer_value(b"hi"));
        assert_eq!(out[3]["overwrite"], true);
        assert_eq!(provider_args(3, "$stat", &args[..1]).len(), 2);
    }

    #[test]
    fn file_calls_work_on_disk() {
        let folder = std::env::temp_dir().join(format!("mirai-fs-provider-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        let file = folder.join("sub").join("a.txt");
        let written = on_disk("$writeFile", &[Arg::Json(file_uri(&file)), buffer_arg(b"abc")]);
        assert_eq!(written, Ok(Reply::Empty));
        assert_eq!(on_disk("$readFile", &[Arg::Json(file_uri(&file))]), Ok(Reply::Buffer(b"abc".to_vec())));
        let Ok(Reply::Json(stat)) = on_disk("$stat", &[Arg::Json(file_uri(&file))]) else { panic!("stat") };
        assert_eq!((stat["type"].as_u64(), stat["size"].as_u64()), (Some(FILE), Some(3)));
        let Ok(Reply::Json(list)) = on_disk("$readdir", &[Arg::Json(file_uri(&folder))]) else { panic!("readdir") };
        assert_eq!(list, json!([["sub", DIRECTORY]]));
        let copy = folder.join("b.txt");
        assert_eq!(on_disk("$copy", &[Arg::Json(file_uri(&file)), Arg::Json(file_uri(&copy)), Arg::Json(json!({}))]), Ok(Reply::Empty));
        let again = on_disk("$copy", &[Arg::Json(file_uri(&file)), Arg::Json(file_uri(&copy)), Arg::Json(json!({ "overwrite": false }))]);
        assert_eq!(again.unwrap_err()["name"], EXISTS);
        assert_eq!(on_disk("$delete", &[Arg::Json(file_uri(&folder)), Arg::Json(json!({ "recursive": true }))]), Ok(Reply::Empty));
        assert_eq!(on_disk("$stat", &[Arg::Json(file_uri(&file))]).unwrap_err()["name"], NOT_FOUND);
    }
}
