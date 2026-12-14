//! `agy acp` ignores the MCP servers an ACP session offers and reads only its own global config
//! (`C:\Users\<user>\.gemini\config\mcp_config.json`), which only that user (and admins) may write.
//! So before every session on an Antigravity account, Mirai puts the session's servers there as that
//! user: the Mirai links for the session's project, and Mirai's library servers as router links (blocked tools
//! stay blocked). Other entries the user added stay.

use anyhow::{Context as _, Result, bail};
use serde_json::{Map, Value, json};
use std::collections::HashMap;
use std::io::Read as _;
use std::path::PathBuf;
use std::sync::Mutex;

const MERGE_SCRIPT: &str = include_str!("agy-mcp-merge.ps1");

/// What was last written per user, so an unchanged list costs nothing.
static LAST_WRITTEN: Mutex<Option<HashMap<String, String>>> = Mutex::new(None);

static WRITE_LOCK: Mutex<()> = Mutex::new(());

fn shared_folder() -> PathBuf {
    PathBuf::from(r"C:\Users\Public\Mirai")
}

/// `acp_servers` entries (`{name, url, headers: [{name, value}]}`) as agy config entries, always with every
/// Mirai server: the file outlives the session, so each Mirai name is rewritten.
fn agy_entries(acp_servers: &Value, mirai_urls: &[(&str, String)]) -> Map<String, Value> {
    let mut entries = Map::new();
    for server in acp_servers.as_array().into_iter().flatten() {
        let (Some(name), Some(url)) = (server.get("name").and_then(Value::as_str), server.get("url").and_then(Value::as_str)) else { continue };
        let mut entry = json!({ "serverUrl": url });
        let headers: Map<String, Value> = server
            .get("headers")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|header| Some((header.get("name")?.as_str()?.to_string(), header.get("value")?.clone())))
            .collect();
        if !headers.is_empty() {
            entry["headers"] = Value::Object(headers);
        }
        entries.insert(name.to_string(), entry);
    }
    for (name, url) in mirai_urls {
        entries.entry(name.to_string()).or_insert_with(|| json!({ "serverUrl": url }));
    }
    entries
}

fn unchanged(windows_user: &str, text: &str) -> bool {
    LAST_WRITTEN.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).as_ref().and_then(|written| written.get(windows_user)).is_some_and(|last| last == text)
}

fn remember(windows_user: &str, text: String) {
    let mut written = LAST_WRITTEN.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    written.get_or_insert_with(HashMap::new).insert(windows_user.to_string(), text);
}

/// The file is shared by every session of this Windows user, so it cannot name one thread. Calls through
/// these links come in without a thread id and count as yours for reviews. The two servers that carry
/// admin and rule editing get this id, which no thread has: mirai-mcp treats it as a worker and refuses.
const SHARED_FILE_THREAD: &str = "shared-config";

/// Links to every Mirai server, scoped by project only; mirai-mcp lists each caller only the project's tools.
fn every_mirai_url(cwd: &str) -> Vec<(&'static str, String)> {
    paths::mirai_servers::SERVERS
        .iter()
        .map(|server| {
            let guarded = server.admin_only || server.path == "memory";
            (server.name, paths::mirai_servers::url_for(server, Some(cwd), guarded.then_some(SHARED_FILE_THREAD)))
        })
        .collect()
}

/// Blocking: runs a short PowerShell as the account's user. Call it off the async threads.
pub fn write_for_session(windows_user: &str, cwd: &str) -> Result<()> {
    // Sessions open in parallel; two writers on one account's file failed with "file in use".
    let _one_writer_at_a_time = WRITE_LOCK.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let entries = agy_entries(&crate::mcp_router::library_servers(cwd), &every_mirai_url(cwd));
    let text = serde_json::to_string_pretty(&Value::Object(entries))?;
    if unchanged(windows_user, &text) {
        return Ok(());
    }
    let folder = shared_folder();
    std::fs::create_dir_all(&folder)?;
    let script = folder.join("agy-mcp-merge.ps1");
    std::fs::write(&script, MERGE_SCRIPT)?;
    let entries_file = folder.join(format!("agy-mcp-{windows_user}.json"));
    std::fs::write(&entries_file, &text)?;
    let home = PathBuf::from(crate::profile_folder::profile_folder(windows_user));
    let (script_path, entries_path) = (script.to_string_lossy().into_owned(), entries_file.to_string_lossy().into_owned());
    let arguments = ["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-File", script_path.as_str(), "-Entries", entries_path.as_str()];
    let mut child = crate::runas::spawn(windows_user, std::path::Path::new(r"C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe"), &arguments, &home)
        .with_context(|| format!("could not run as {windows_user}"))?;
    drop(child.stdin);
    let mut errors = String::new();
    let _ = child.stderr.read_to_string(&mut errors);
    let mut output = String::new();
    let _ = child.stdout.read_to_string(&mut output);
    if !errors.trim().is_empty() {
        bail!("agy config for {windows_user}: {}", errors.trim());
    }
    remember(windows_user, text);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn entries_always_carry_every_mirai_link_scoped_by_project() {
        let mirai_urls = every_mirai_url("F:\\vms");
        let entries = agy_entries(&json!([{ "name": "remote-sync", "url": "http://127.0.0.1:10130/router/remote-sync", "headers": [] }]), &mirai_urls);
        assert_eq!(entries["mirai"]["serverUrl"], "http://127.0.0.1:10130/mcp?project=F%3A%5Cvms");
        assert_eq!(entries["mirai-browser"]["serverUrl"], "http://127.0.0.1:10130/mcp/browser?project=F%3A%5Cvms");
        assert_eq!(entries["mirai-admin"]["serverUrl"], "http://127.0.0.1:10130/mcp/admin?project=F%3A%5Cvms&thread=shared-config");
        assert_eq!(entries["mirai-memory"]["serverUrl"], "http://127.0.0.1:10130/mcp/memory?project=F%3A%5Cvms&thread=shared-config");
        assert_eq!(entries["remote-sync"]["serverUrl"], "http://127.0.0.1:10130/router/remote-sync");
    }

    #[test]
    fn headers_become_an_object() {
        let entries = agy_entries(&json!([{ "name": "web", "url": "http://x", "headers": [{ "name": "Authorization", "value": "Bearer t" }] }]), &[]);
        assert_eq!(entries["web"]["headers"]["Authorization"], "Bearer t");
    }
}
