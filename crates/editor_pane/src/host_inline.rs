//! Inline completions (grey ghost text after the caret) from VS Code extensions: Windsurf / Codeium and the other AI
//! extensions that call `registerInlineCompletionItemProvider`. The editor asks once typing stops; Tab accepts, and the
//! item's command then runs in the host (extensions count accepted suggestions that way). The host keeps every list it
//! returns, with the commands its items carry, until Mirai frees it: a file's lists are freed when its next request
//! starts. The host's answers are read by pure functions here, unit tested.

use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use gpui_component::input::Rope;
use lsp_types::{Command, InlineCompletionItem, Position};
use serde_json::{Value, json};
use vscode_exthost::app_host::app_host;
use vscode_exthost::features::language::LanguageFeatures;
use vscode_exthost::features::registry::ProviderKind;

use crate::host_edits::{doc_uri, host_language_id};
use crate::text_edits::{offset_to_position_rope, position_to_offset_rope};

/// AI extensions answer over the network, so they get a little longer than hover or definition.
const WAIT: Duration = Duration::from_secs(4);
const COMMAND_TIMEOUT: Duration = Duration::from_secs(10);

#[derive(Default)]
struct Lists {
    /// (host generation, provider handle, list id) of every list the host still keeps for this file.
    live: Vec<(u64, u64, u64)>,
    /// The last item shown from an extension, so its acceptance runs its command and a language server's does not.
    shown: Option<InlineCompletionItem>,
}

/// One file's inline completion lists in the host.
#[derive(Clone, Default)]
pub(crate) struct LiveLists(Arc<Mutex<Lists>>);

impl LiveLists {
    fn keep(&self, generation: u64, handle: u64, pid: u64) {
        if let Ok(mut lists) = self.0.lock() {
            lists.live.push((generation, handle, pid));
        }
    }

    /// Frees every list of this host; lists of an older host went with it.
    fn free(&self, generation: u64, features: &LanguageFeatures) {
        let live = self.0.lock().map(|mut lists| std::mem::take(&mut lists.live)).unwrap_or_default();
        for (_, handle, pid) in live.into_iter().filter(|(made_by, _, _)| *made_by == generation) {
            features.free_inline_completions(handle, pid);
        }
    }

    fn set_shown(&self, item: Option<InlineCompletionItem>) {
        if let Ok(mut lists) = self.0.lock() {
            lists.shown = item;
        }
    }

    /// Whether `item` is the extension item shown last; forgets it either way.
    fn take_shown(&self, item: &InlineCompletionItem) -> bool {
        self.0.lock().ok().and_then(|mut lists| lists.shown.take()).is_some_and(|shown| shown == *item)
    }
}

/// The ghost text extensions offer at `offset`: the first usable item, providers in registration order (newest first).
pub(crate) fn host_inline_completion(path: &PathBuf, text: &Rope, offset: usize, lists: &LiveLists) -> Option<InlineCompletionItem> {
    let linked = app_host().linked().filter(|linked| linked.is_running())?;
    lists.free(linked.generation, &linked.language);
    lists.set_shown(None);
    let uri = doc_uri(path);
    let handles: Vec<u64> = linked
        .registry
        .lock()
        .map(|registry| registry.providers_for(ProviderKind::InlineCompletion, &host_language_id(path), "file", &uri.path).into_iter().map(|provider| provider.handle).collect())
        .unwrap_or_default();
    if handles.is_empty() {
        return None;
    }
    // The host counts columns in UTF-16 units, as LSP does.
    let position = offset_to_position_rope(text, offset);
    let receivers: Vec<_> = handles.into_iter().map(|handle| (handle, linked.language.inline_completions(handle, &uri, position.line, position.character))).collect();
    let deadline = Instant::now() + WAIT;
    let mut found = None;
    for (handle, receiver) in receivers {
        let Ok(Ok(answer)) = receiver.recv_timeout(deadline.saturating_duration_since(Instant::now())) else { continue };
        if let Some(pid) = answer["pid"].as_u64() {
            lists.keep(linked.generation, handle, pid);
        }
        if found.is_none() {
            found = answer["items"].as_array().into_iter().flatten().find_map(|item| ghost_item(item, text, offset));
        }
    }
    lists.set_shown(found.clone());
    found
}

/// Runs the command of an accepted extension item in the host. Returns false for an item that came from elsewhere.
pub(crate) fn accepted(item: &InlineCompletionItem, lists: &LiveLists) -> bool {
    if !lists.take_shown(item) {
        return false;
    }
    let Some(command) = &item.command else { return true };
    let Some(linked) = app_host().linked().filter(|linked| linked.is_running()) else { return true };
    let mut call = vec![json!(command.command)];
    call.extend(command.arguments.iter().flatten().cloned());
    let id = linked.handle.allocate_call_id();
    linked.handle.send_call(id, "ExtHostCommands", "$executeContributedCommand", serde_json::to_vec(&call).unwrap_or_default(), COMMAND_TIMEOUT, Box::new(|_| {}));
    true
}

/// A host item (`{ insertText, range?, command? }`) as ghost text after the caret, or None when it is a snippet or
/// would change text it does not keep.
fn ghost_item(item: &Value, text: &Rope, offset: usize) -> Option<InlineCompletionItem> {
    let insert = item["insertText"].as_str()?;
    let (before, after) = match host_range(&item["range"]) {
        Some((start, end)) => {
            let (start, end) = (position_to_offset_rope(text, start), position_to_offset_rope(text, end));
            if start > offset || end < offset {
                return None;
            }
            (text.slice(start..offset).to_string(), text.slice(offset..end).to_string())
        }
        None => (String::new(), String::new()),
    };
    Some(InlineCompletionItem { insert_text: ghost_text(insert, &before, &after)?, filter_text: None, range: None, command: host_command(&item["command"]), insert_text_format: None })
}

/// A 1-based `IRange` as zero-based start and end.
fn host_range(value: &Value) -> Option<(Position, Position)> {
    let number = |key: &str| value[key].as_u64().map(|number| number.saturating_sub(1) as u32);
    Some((Position::new(number("startLineNumber")?, number("startColumn")?), Position::new(number("endLineNumber")?, number("endColumn")?)))
}

/// What to type at the caret for an item that replaces `before` (its range start to the caret) and `after` (the
/// caret to its range end). It must keep both; text after the caret that is only spaces may be dropped.
fn ghost_text(insert: &str, before: &str, after: &str) -> Option<String> {
    let rest = insert.strip_prefix(before)?;
    let rest = if after.is_empty() { rest } else { rest.strip_suffix(after).or_else(|| after.trim().is_empty().then_some(rest))? };
    (!rest.is_empty()).then(|| rest.to_owned())
}

/// The `ICommandDto` an item carries.
fn host_command(command: &Value) -> Option<Command> {
    let id = command["id"].as_str()?;
    Some(Command { title: command["title"].as_str().unwrap_or_default().to_owned(), command: id.to_owned(), arguments: command["arguments"].as_array().cloned() })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn ghost_text_keeps_the_typed_prefix_and_the_text_after_the_caret() {
        assert_eq!(ghost_text("hello()", "", "").as_deref(), Some("hello()"));
        assert_eq!(ghost_text("let total = a + b;", "let to", "").as_deref(), Some("tal = a + b;"));
        assert_eq!(ghost_text("print(name)", "print(", ")").as_deref(), Some("name"));
        assert_eq!(ghost_text("x = 1", "x", "  ").as_deref(), Some(" = 1"));
        assert_eq!(ghost_text("foo", "bar", ""), None);
        assert_eq!(ghost_text("print(name", "print(", ")"), None);
        assert_eq!(ghost_text("abc", "abc", ""), None);
    }

    #[::core::prelude::v1::test]
    fn items_read_the_range_and_command() {
        let text = Rope::from("fn main() {\n    let to\n}\n");
        let offset = position_to_offset_rope(&text, Position::new(1, 10));
        let item = json!({
            "insertText": "let total = 1;",
            "range": { "startLineNumber": 2, "startColumn": 5, "endLineNumber": 2, "endColumn": 11 },
            "command": { "id": "__vsc1", "title": "", "arguments": ["codeium.acceptCompletion /1"] },
            "pid": 3, "idx": 0
        });
        let ghost = ghost_item(&item, &text, offset).unwrap();
        assert_eq!(ghost.insert_text, "tal = 1;");
        assert_eq!(ghost.command.unwrap().arguments.unwrap(), [json!("codeium.acceptCompletion /1")]);
        assert!(ghost_item(&json!({ "insertText": { "snippet": "x$0" } }), &text, offset).is_none());
        let elsewhere = json!({ "insertText": "x", "range": { "startLineNumber": 1, "startColumn": 1, "endLineNumber": 1, "endColumn": 2 } });
        assert!(ghost_item(&elsewhere, &text, offset).is_none());
    }

    #[::core::prelude::v1::test]
    fn only_the_shown_extension_item_counts_as_accepted() {
        let lists = LiveLists::default();
        let item = InlineCompletionItem { insert_text: "a".into(), filter_text: None, range: None, command: None, insert_text_format: None };
        lists.set_shown(Some(item.clone()));
        let other = InlineCompletionItem { insert_text: "b".into(), ..item.clone() };
        assert!(!accepted(&other, &lists));
        lists.set_shown(Some(item.clone()));
        assert!(accepted(&item, &lists));
        assert!(!accepted(&item, &lists));
    }
}
