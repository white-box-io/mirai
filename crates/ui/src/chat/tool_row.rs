//! A tool call as one step on the rail: marker, verb, object, and a mark when it failed (see `steps`).

use gpui_kit::*;

use super::steps::{OnStepClick, StepLine, StepState, step_line};
use crate::OpenPath;

struct KindLook {
    done: &'static str,
    doing: &'static str,
    /// Words a title may start with that only repeat the verb.
    repeats: &'static [&'static str],
}

fn look(done: &'static str, doing: &'static str, repeats: &'static [&'static str]) -> Option<KindLook> {
    Some(KindLook { done, doing, repeats })
}

fn kind_look(kind: &str) -> Option<KindLook> {
    match kind {
        "read" => look("Read", "Reading", &["read"]),
        "edit" => look("Edited", "Editing", &["edit", "edited", "write"]),
        "delete" => look("Deleted", "Deleting", &["delete"]),
        "move" => look("Moved", "Moving", &["move"]),
        "search" => look("Searched", "Searching", &["search", "searched"]),
        "execute" => look("Ran", "Running", &["run", "ran"]),
        "fetch" => look("Fetched", "Fetching", &["fetch", "web"]),
        "think" => look("Thought", "Thinking", &["think"]),
        _ => None,
    }
}

fn without_repeated_verb<'a>(title: &'a str, repeats: &[&str]) -> &'a str {
    match title.split_once(' ') {
        Some((first, rest)) if repeats.iter().any(|word| first.eq_ignore_ascii_case(word)) => rest.trim_start(),
        _ => title,
    }
}

/// The verb and the object of a call; an unknown kind takes the title's first words as its verb.
fn parts<'a>(title: &'a str, look: Option<&KindLook>, verb: &'static str) -> (String, &'a str) {
    let title = title.lines().next().unwrap_or_default().trim();
    match look {
        Some(look) => (verb.to_string(), without_repeated_verb(title, look.repeats)),
        None => match title.split_once(' ') {
            Some((first, rest)) => (first.to_string(), rest),
            None => (String::new(), title),
        },
    }
}

/// What a running call is doing: ("Reading", "vcard/router.php").
pub fn live_tool_parts(title: &str, kind: &str) -> (String, String) {
    let look = kind_look(kind);
    let (verb, object) = parts(title, look.as_ref(), look.as_ref().map(|look| look.doing).unwrap_or_default());
    (verb, object.to_string())
}

/// What a finished call did: ("Read", "vcard/router.php").
pub fn done_tool_parts(title: &str, kind: &str) -> (String, String) {
    let look = kind_look(kind);
    let (verb, object) = parts(title, look.as_ref(), look.as_ref().map(|look| look.done).unwrap_or_default());
    (verb, object.to_string())
}

/// A command without the shell's own path in front: `"C:\...\pwsh.exe" -NoProfile -Command "git status"` reads `git status`.
pub fn clean_command(command: &str) -> String {
    let mut rest = command.trim();
    // The program itself, quoted or not, when it is a full path to a shell.
    let (program, after) = if let Some(stripped) = rest.strip_prefix('"') {
        match stripped.split_once('"') { Some((program, after)) => (program, after), None => return rest.to_string() }
    } else {
        rest.split_once(' ').unwrap_or((rest, ""))
    };
    let name = program.rsplit(['\\', '/']).next().unwrap_or(program).to_ascii_lowercase();
    if !matches!(name.as_str(), "pwsh.exe" | "pwsh" | "powershell.exe" | "powershell" | "cmd.exe" | "cmd" | "bash" | "bash.exe" | "sh") {
        return rest.to_string();
    }
    rest = after.trim();
    loop {
        let lower = rest.to_ascii_lowercase();
        let flag = ["-noprofile", "-nologo", "-noninteractive", "-command", "-c", "/c", "/d", "/s", "-lc"].into_iter().find(|flag| lower.starts_with(flag) && lower[flag.len()..].starts_with(' '));
        match flag { Some(flag) => rest = rest[flag.len()..].trim_start(), None => break }
    }
    let rest = rest.strip_prefix('"').and_then(|inner| inner.strip_suffix('"')).unwrap_or(rest);
    if rest.is_empty() { command.trim().to_string() } else { rest.to_string() }
}

/// A tool from an MCP server, like `mirai-memory.rules_get` or `mcp__mirai-memory__rules_get`: ("rules get", "memory").
pub fn mcp_tool_name(title: &str) -> Option<(String, String)> {
    let title = title.trim();
    if title.contains(' ') { return None; }
    let (server, tool) = if let Some(rest) = title.strip_prefix("mcp__") { rest.split_once("__")? } else { title.split_once('.')? };
    if server.is_empty() || tool.is_empty() || tool.contains('/') || tool.contains('\\') { return None; }
    // "index.php" is a file, not a tool: a tool name has an underscore, or its server a dash.
    if !title.starts_with("mcp__") && !tool.contains('_') && !server.contains('-') { return None; }
    let server = server.strip_prefix("mirai-").unwrap_or(server).replace(['_', '-'], " ");
    Some((tool.replace(['_', '-'], " "), server))
}

/// The path a file call's object ends with, to open it on a click.
pub fn file_target<'a>(object: &'a str, kind: &str) -> Option<&'a str> {
    if !matches!(kind, "read" | "edit" | "delete" | "move") {
        return None;
    }
    object.split_whitespace().last().filter(|word| word.contains('/') || word.contains('\\') || word.contains('.'))
}

/// A path's file name, and its folder as a quieter note; anything that is not a path stays whole.
pub fn split_path(object: &str) -> (String, Option<String>) {
    let clean = object.replace('\\', "/");
    match clean.rsplit_once('/') {
        Some((folder, name)) if !name.is_empty() && !clean.contains(' ') => (name.to_string(), Some(folder.to_string())),
        _ => (object.to_string(), None),
    }
}

/// The step line of a call. `body` and `on_click` come from a caller that opens the call's box.
pub fn tool_step(id: SharedString, title: &str, kind: &str, status: &str, open_path: Option<&OpenPath>, open: bool, on_click: Option<OnStepClick>, body: Option<AnyElement>, cx: &App) -> Div {
    let state = StepState::from_status(status);
    let (verb, object) = if state == StepState::Running { live_tool_parts(title, kind) } else { done_tool_parts(title, kind) };
    let on_object: Option<OnStepClick> = match (open_path, file_target(&object, kind)) {
        (Some(open_path), Some(path)) => {
            let (open_path, path) = (open_path.clone(), path.to_string());
            Some(Box::new(move |_, window, cx| open_path(&path, window, cx)))
        }
        _ => None,
    };
    let is_file = matches!(kind, "read" | "edit" | "delete" | "move");
    let mcp = (!is_file).then(|| mcp_tool_name(title)).flatten();
    let verb = if mcp.is_some() { (if state == StepState::Running { "Using" } else { "Used" }).to_string() } else { verb };
    let (object, detail) = match mcp {
        Some((tool, server)) => (tool, Some(server)),
        None if is_file => {
            let (name, folder) = split_path(&object);
            (name, folder.map(|folder| super::steps::short_folder(&folder)))
        }
        None if kind == "execute" => (clean_command(&object), None),
        None => (object, None),
    };
    let line = StepLine {
        state,
        verb: verb.into(),
        object: object.into(),
        detail: detail.map(SharedString::from),
        meta: None,
        tag: (state == StepState::Failed).then(|| SharedString::from("Failed")),
        on_object,
    };
    step_line(id, line, open, on_click, body, cx)
}

/// A call's step line with nothing to open.
pub fn tool_row(id: SharedString, title: &str, kind: &str, status: &str, open_path: Option<&OpenPath>, cx: &App) -> impl IntoElement {
    tool_step(id, title, kind, status, open_path, false, None, None, cx)
}

#[cfg(test)]
mod tests {
    use super::{clean_command, file_target, live_tool_parts, mcp_tool_name, split_path};

    #[::core::prelude::v1::test]
    fn commands_and_mcp_tools_read_short() {
        assert_eq!(clean_command("\"C:\\Apps\\pwsh.exe\" -NoProfile -Command \"git status\""), "git status");
        assert_eq!(clean_command("cargo check"), "cargo check");
        assert_eq!(mcp_tool_name("mirai-memory.rules_get"), Some(("rules get".to_string(), "memory".to_string())));
        assert_eq!(mcp_tool_name("index.php"), None);
        assert_eq!(mcp_tool_name("read the notes"), None);
    }

    #[::core::prelude::v1::test]
    fn the_verb_is_not_said_twice() {
        assert_eq!(live_tool_parts("Read vcard/router.php", "read"), ("Reading".to_string(), "vcard/router.php".to_string()));
        assert_eq!(live_tool_parts("cargo check", "execute"), ("Running".to_string(), "cargo check".to_string()));
        assert_eq!(live_tool_parts("mcp query", "other"), ("mcp".to_string(), "query".to_string()));
    }

    #[::core::prelude::v1::test]
    fn only_file_calls_open_a_path() {
        assert_eq!(file_target("vcard/router.php", "read"), Some("vcard/router.php"));
        assert_eq!(file_target("vcard/router.php", "search"), None);
        assert_eq!(file_target("the notes", "read"), None);
    }

    #[::core::prelude::v1::test]
    fn paths_split_into_name_and_folder() {
        assert_eq!(split_path("crates\\mmwm\\src\\cache.rs"), ("cache.rs".to_string(), Some("crates/mmwm/src".to_string())));
        assert_eq!(split_path("cargo test -p mmwm"), ("cargo test -p mmwm".to_string(), None));
    }
}
