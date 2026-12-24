//! What an agent's permission request is about, in the words `access::judge` takes. ACP and Codex.

use super::*;
use crate::access::{AccessRequest, RequestKind};

/// A command given as one string, or as the list of its arguments.
fn command_text(command: &Value) -> Option<String> {
    if let Some(text) = command.as_str() {
        return Some(text.to_string()).filter(|text| !text.is_empty());
    }
    let arguments = command.as_array()?.iter().map(|argument| quoted(argument.as_str()?)).collect::<Option<Vec<_>>>()?;
    Some(arguments.join(" ")).filter(|text| !text.is_empty())
}

/// Quotes an argument so it reads back as one word; None when that cannot be done.
fn quoted(argument: &str) -> Option<String> {
    let plain = !argument.is_empty() && !argument.contains(|character: char| character.is_whitespace() || "'\"&|;(){}#^".contains(character));
    if plain {
        Some(argument.to_string())
    } else if !argument.contains('\'') {
        Some(format!("'{argument}'"))
    } else {
        (!argument.contains('"')).then(|| format!("\"{argument}\""))
    }
}

/// The files a tool call names: its locations and the diffs it shows.
fn tool_paths(tool_call: &Value) -> Vec<String> {
    let listed = |field: &str| tool_call.get(field).and_then(Value::as_array).into_iter().flatten();
    listed("locations").chain(listed("content")).filter_map(|entry| entry.get("path")?.as_str().map(String::from)).collect()
}

pub(super) fn acp_access_request(tool_call: &Value) -> AccessRequest {
    let kind = RequestKind::from_tool_kind(tool_call.get("kind").and_then(Value::as_str).unwrap_or_default());
    let command = (kind == RequestKind::Command)
        .then(|| tool_call.pointer("/rawInput/command").and_then(command_text).or_else(|| tool_call.get("title").and_then(command_text)))
        .flatten();
    AccessRequest { kind, command, paths: tool_paths(tool_call) }
}

/// The id of the Codex item or call the approval is about.
pub(super) fn codex_item_id(params: &Value) -> Option<&str> {
    params.get("itemId").or_else(|| params.get("callId")).and_then(Value::as_str)
}

/// `tool_call` is what the earlier `item/started` said. None for a method that is no approval.
pub(super) fn codex_access_request(method: &str, params: &Value, tool_call: &Value) -> Option<AccessRequest> {
    let is_command = match method {
        "item/commandExecution/requestApproval" | "execCommandApproval" => true,
        "item/fileChange/requestApproval" | "applyPatchApproval" => false,
        _ => return None,
    };
    if is_command {
        let command = params.get("command").and_then(command_text).or_else(|| tool_call.get("title").and_then(command_text));
        return Some(AccessRequest { kind: RequestKind::Command, command, paths: Vec::new() });
    }
    let mut paths = tool_paths(tool_call);
    for (path, change) in params.get("fileChanges").and_then(Value::as_object).into_iter().flatten() {
        paths.push(path.clone());
        let moved_to = change.pointer("/update/move_path").or_else(|| change.get("move_path")).and_then(Value::as_str);
        paths.extend(moved_to.map(String::from));
    }
    // A root the agent wants to write to counts as one more path, but never stands in for unknown files.
    if !paths.is_empty() {
        paths.extend(params.get("grantRoot").and_then(Value::as_str).map(String::from));
    }
    Some(AccessRequest { kind: RequestKind::Edit, command: None, paths })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn an_argument_list_keeps_its_script_together() {
        assert_eq!(command_text(&json!(["bash", "-lc", "ls && rm x"])).as_deref(), Some("bash -lc 'ls && rm x'"));
    }

    /// The shape Mirai's own agents (mirai_agent, mini_agent) send: the command is read from rawInput,
    /// not from the title, which they cut at 120 characters.
    #[::core::prelude::v1::test]
    fn mirai_agent_requests_are_judged_by_the_whole_command() {
        use crate::access::{judge, AccessLevel, SessionAccess, Verdict};
        let command = format!("git status && del /q {}", "x".repeat(200));
        let shell = json!({ "toolCallId": "c1", "title": "git status", "kind": "execute", "rawInput": { "command": command }, "locations": [] });
        let request = acp_access_request(&shell);
        assert_eq!(request.command.as_deref(), Some(command.as_str()));
        let access = SessionAccess { level: AccessLevel::Edit, allowed_commands: vec!["git status".into()], project_root: "F:/mirai".into(), hold_changes: false };
        assert_eq!(judge(&access, &request), Verdict::AskUser);
        let edit = json!({ "toolCallId": "c2", "kind": "edit", "rawInput": { "path": "src/a.rs" }, "locations": [{ "path": "F:/mirai/src/a.rs" }] });
        assert_eq!(judge(&access, &acp_access_request(&edit)), Verdict::Allow);
        let outside = json!({ "toolCallId": "c3", "kind": "edit", "locations": [{ "path": "C:/Windows/a.txt" }] });
        assert_eq!(judge(&access, &acp_access_request(&outside)), Verdict::AskUser);
        let read_only = SessionAccess { level: AccessLevel::ReadOnly, ..access };
        assert_eq!(judge(&read_only, &acp_access_request(&edit)), Verdict::Deny);
    }

    #[::core::prelude::v1::test]
    fn a_file_change_without_known_files_has_no_paths() {
        let params = json!({ "itemId": "1", "grantRoot": "F:/mirai" });
        let request = codex_access_request("item/fileChange/requestApproval", &params, &json!({})).unwrap();
        assert!(request.paths.is_empty());
    }
}
