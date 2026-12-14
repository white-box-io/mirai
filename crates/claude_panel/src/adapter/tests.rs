use super::*;
use agent::mcp_router::{ServerEntry, ServerKind};

fn launch(cli: LeaderCli, claude_session: Option<&'static str>, cline_session: Option<&'static str>, resume: bool) -> LeaderLaunch<'static> {
    LeaderLaunch { cli, account: None, working_folder: "F:/p", leader_note: "note", session_number: 1, scope_folder: None, claude_session, cline_session, resume, cline_options: None }
}

fn session_args(cli: LeaderCli, claude_session: Option<&'static str>, cline_session: Option<&'static str>, resume: bool, program: &str, start: &[&str]) -> Vec<String> {
    let mut args: Vec<String> = start.iter().map(|arg| arg.to_string()).collect();
    add_session_args(&launch(cli, claude_session, cline_session, resume), program, &mut args);
    args
}

#[test]
fn claude_starts_with_its_id_and_resumes_it() {
    assert_eq!(session_args(LeaderCli::Claude, Some("abc"), None, false, "claude.exe", &[]), ["--session-id", "abc"]);
    assert_eq!(session_args(LeaderCli::Claude, Some("abc"), None, true, "claude.exe", &[]), ["--resume", "abc"]);
}

#[test]
fn cline_resumes_with_id_only_when_resuming() {
    assert_eq!(session_args(LeaderCli::Cline, None, Some("sess-1"), true, "node.exe", &["cline", "--tui"]), ["cline", "--tui", "--id", "sess-1"]);
    assert_eq!(session_args(LeaderCli::Cline, None, Some("sess-1"), false, "node.exe", &["cline", "--tui"]), ["cline", "--tui"]);
    assert_eq!(session_args(LeaderCli::Cline, None, None, true, "node.exe", &["cline", "--tui"]), ["cline", "--tui"]);
}

#[test]
fn other_clis_continue_their_last_conversation() {
    assert_eq!(session_args(LeaderCli::Codex, None, None, true, "node.exe", &["codex.js", "--x"]), ["codex.js", "resume", "--last", "--x"]);
    assert_eq!(session_args(LeaderCli::Codex, None, None, true, "codex.exe", &["--x"]), ["resume", "--last", "--x"]);
    assert_eq!(session_args(LeaderCli::OpenCode, None, None, true, "opencode.exe", &[]), ["--continue"]);
    assert_eq!(session_args(LeaderCli::Kiro, None, None, true, "kiro-cli.exe", &["chat"]), ["chat", "--resume"]);
    assert_eq!(session_args(LeaderCli::Antigravity, None, None, true, "agy.exe", &["--skip", "--prompt-interactive", "note"]), ["--skip", "--continue"]);
}

#[test]
fn fresh_sessions_get_no_resume_flag() {
    assert_eq!(session_args(LeaderCli::Kiro, None, None, false, "kiro-cli.exe", &["chat"]), ["chat"]);
}

fn http_entry(name: &str, url: &str) -> ServerEntry {
    ServerEntry { name: name.into(), kind: ServerKind::Http { url: url.into(), headers: vec![] }, disabled: false, blocked_tools: vec![] }
}

fn stdio_entry(name: &str) -> ServerEntry {
    ServerEntry {
        name: name.into(),
        kind: ServerKind::Stdio { command: "node".into(), args: vec!["F:/x/index.js".into()], env: vec![("ROOT".into(), "F:/y".into())] },
        disabled: false,
        blocked_tools: vec![],
    }
}

#[test]
fn codex_user_server_names_skip_sub_tables() {
    let config = "[mcp_servers.figma-console]\ncommand = \"npx\"\n[mcp_servers.figma-console.env]\nA = \"1\"\n[mcp_servers.\"web\"]\n";
    assert_eq!(codex_server_names_in(config), vec!["figma-console", "web"]);
}

#[test]
fn codex_http_server_gets_url_override() {
    let entry = http_entry("web-search", "http://localhost:9/mcp");
    let overrides = codex_server_overrides(&entry);
    assert_eq!(overrides, vec!["mcp_servers.web-search.url=\"http://localhost:9/mcp\""]);
}

#[test]
fn codex_stdio_server_becomes_router_url() {
    let entry = stdio_entry("mysql-mcp");
    let overrides = codex_server_overrides(&entry);
    assert_eq!(overrides.len(), 1);
    assert!(overrides[0].contains("/router/mysql-mcp"));
}

#[test]
fn opencode_server_uses_remote_type() {
    let entry = http_entry("remote-sync", "http://x/mcp");
    let server = opencode_server(&entry);
    assert_eq!(server["type"], "remote");
    assert_eq!(server["url"], "http://x/mcp");
}

#[test]
fn opencode_stdio_becomes_remote_via_router() {
    let entry = stdio_entry("remote-sync");
    let server = opencode_server(&entry);
    assert_eq!(server["type"], "remote");
    assert!(server["url"].as_str().unwrap().contains("/router/remote-sync"));
}

#[test]
fn antigravity_http_uses_server_url() {
    let entry = http_entry("web", "http://x");
    let server = antigravity_server(&entry);
    assert_eq!(server["serverUrl"], "http://x");
}

#[test]
fn antigravity_stdio_becomes_router_url() {
    let entry = stdio_entry("mysql-mcp");
    let server = antigravity_server(&entry);
    assert!(server["serverUrl"].as_str().unwrap().contains("/router/mysql-mcp"));
}

#[test]
fn kiro_server_uses_http_type() {
    let entry = http_entry("files", "http://localhost:5/mcp");
    let server = kiro_server(&entry);
    assert_eq!(server["type"], "http");
    assert_eq!(server["url"], "http://localhost:5/mcp");
}

#[test]
fn cline_server_uses_streamable_http_type() {
    let entry = http_entry("web-tools", "http://localhost:8/mcp");
    let server = cline_server(&entry);
    assert_eq!(server["type"], "streamableHttp");
    assert_eq!(server["url"], "http://localhost:8/mcp");
}

#[test]
fn cline_stdio_becomes_router_url() {
    let entry = stdio_entry("file-tools");
    let server = cline_server(&entry);
    assert_eq!(server["type"], "streamableHttp");
    assert!(server["url"].as_str().unwrap().contains("/router/file-tools"));
}

#[test]
fn cline_defaults_open_the_tui_without_asking() {
    assert_eq!(cline_flags(None), ["--tui", "--auto-approve=true"]);
}

#[test]
fn cline_ask_turns_auto_approve_off_and_defaults_stay_silent() {
    let options = ClineOptions { auto_approve: "ask".into(), ..ClineOptions::default() };
    assert_eq!(cline_flags(Some(&options)), ["--tui", "--auto-approve=false"]);
}

#[test]
fn cline_custom_options_add_thinking_and_compaction_flags() {
    let options = ClineOptions { thinking: "high".into(), compaction: "basic".into(), auto_approve: "always".into() };
    assert_eq!(cline_flags(Some(&options)), ["--tui", "--auto-approve=true", "--thinking=high", "--compaction=basic"]);
}
