//! The server lists each provider gets: ACP `mcpServers` (Claude, OpenCode, Qoder, Kiro, Cline) and the
//! Codex `config` override. Antigravity's file entries are tested in `agy_worker_config.rs`.

use super::*;

fn stdio(name: &str) -> ServerEntry {
    ServerEntry { name: name.into(), kind: ServerKind::Stdio { command: "npx".into(), args: vec![], env: vec![] }, disabled: false, blocked_tools: vec![] }
}

fn http(name: &str, url: &str) -> ServerEntry {
    ServerEntry { name: name.into(), kind: ServerKind::Http { url: url.into(), headers: vec![("A".into(), "b".into())] }, disabled: false, blocked_tools: vec![] }
}

fn mirai_urls() -> Vec<(&'static str, String)> {
    paths::mirai_servers::urls_for(Some("F:\\app"), Some("t7"), None, false)
}

#[test]
fn acp_list_has_library_and_every_mirai_server() {
    let servers = acp_entries(&[stdio("files"), http("web", "http://localhost:9/mcp")], &mirai_urls());
    let names = server_names(&servers);
    assert_eq!(names, ["files", "web", "mirai", "mirai-browser", "mirai-mysql", "mirai-office", "mirai-memory", "mirai-brain"]);
    let list = servers.as_array().unwrap();
    assert!(list.iter().all(|server| server["type"] == "http"));
    assert_eq!(list[0]["url"], format!("http://127.0.0.1:{}/router/files", paths::mcp_port()));
    assert_eq!(list[1]["headers"], json!([{ "name": "A", "value": "b" }]));
    assert!(list[2]["url"].as_str().unwrap().ends_with("/mcp?project=F%3A%5Capp&thread=t7"));
}

#[test]
fn acp_list_names_never_use_the_old_mirai_names() {
    let servers = acp_entries(&[], &paths::mirai_servers::urls_for(None, None, None, true));
    assert!(server_names(&servers).iter().all(|name| name.starts_with("mirai")));
    assert!(server_names(&servers).contains(&"mirai-admin".to_string()));
}

#[test]
fn codex_override_skips_servers_the_project_defines() {
    let config = codex_entries(&[stdio("files"), http("web", "http://localhost:9/mcp")], &mirai_urls(), &["files".to_string()]).unwrap();
    let names = server_names(&config);
    assert!(!names.contains(&"files".to_string()));
    assert!(names.contains(&"web".to_string()) && names.contains(&"mirai-mysql".to_string()));
    assert_eq!(config["mcp_servers"]["web"]["http_headers"]["A"], "b");
}

#[test]
fn codex_override_is_none_without_servers() {
    assert!(codex_entries(&[], &[], &[]).is_none());
}

#[test]
fn workers_without_admin_get_no_admin_server() {
    let servers = acp_entries(&[], &mirai_urls());
    assert!(!server_names(&servers).contains(&"mirai-admin".to_string()));
}
