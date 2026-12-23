//! Code actions (quick fixes, Ctrl+.) and parameter hints from VS Code extensions: ESLint's "Fix this problem",
//! Intelephense's imports, and the signature of the function being typed. Asked alongside the language server;
//! an action's edit goes through the pane's usual workspace edit, and its command runs in the extension host.
//! The host's answers are read by pure functions here, unit tested.

use std::collections::HashMap;
use std::path::PathBuf;
use std::time::Duration;

use gpui_component::input::{CodeActionProvider, EditorState, RopeExt as _};
use gpui_kit::*;
use lsp_types::{CodeAction, CodeActionKind, Command, Position, SignatureHelp, SignatureInformation, WorkspaceEdit};
use serde_json::{Value, json};
use vscode_exthost::app_host::app_host;
use vscode_exthost::features::registry::ProviderKind;

use crate::EditorPane;
use crate::host_language::ask_host_within;

const WAIT: Duration = Duration::from_secs(3);
const COMMAND_TIMEOUT: Duration = Duration::from_secs(10);

/// Mirai's own action data: which command to run in the host, kept on the action until it is chosen.
const HOST_COMMAND: &str = "mirai.hostCommand";

/// `{ edits: [{ resource, textEdit }] }` as an LSP workspace edit.
fn workspace_edit(dto: &Value) -> Option<WorkspaceEdit> {
    let files = crate::host_symbols::rename_file_edits(dto).ok()?;
    if files.is_empty() {
        return None;
    }
    let mut changes = HashMap::new();
    for file in files {
        let uri = lsp_client::path_to_uri(&file.path).parse().ok()?;
        changes.insert(uri, file.edits);
    }
    Some(WorkspaceEdit { changes: Some(changes), ..Default::default() })
}

/// `{ actions: [{ title, edit?, command?, kind?, isPreferred?, disabled? }] }` as LSP code actions. Disabled ones
/// and ones with neither an edit nor a command are left out.
pub(crate) fn code_actions(answer: &Value) -> Vec<CodeAction> {
    answer["actions"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|action| action["disabled"].is_null())
        .filter_map(|action| {
            let title = action["title"].as_str()?.to_owned();
            let edit = workspace_edit(&action["edit"]);
            let command = action["command"]["id"].as_str().map(|id| Command { title: title.clone(), command: id.to_owned(), arguments: action["command"]["arguments"].as_array().cloned() });
            if edit.is_none() && command.is_none() {
                return None;
            }
            Some(CodeAction {
                title,
                kind: action["kind"].as_str().map(|kind| CodeActionKind::from(kind.to_owned())),
                is_preferred: action["isPreferred"].as_bool(),
                edit,
                data: command.as_ref().map(|command| json!({ HOST_COMMAND: { "id": command.command, "arguments": command.arguments } })),
                command,
                ..Default::default()
            })
        })
        .collect()
}

/// A host `SignatureHelp` (documentation as `{ value }` markdown) as the LSP one.
pub(crate) fn signature_help(answer: &Value) -> Option<SignatureHelp> {
    let text = |value: &Value| value.as_str().map(str::to_owned).or_else(|| value["value"].as_str().map(str::to_owned));
    let documentation = |value: &Value| text(value).map(lsp_types::Documentation::String);
    let signatures: Vec<SignatureInformation> = answer["signatures"]
        .as_array()?
        .iter()
        .filter_map(|signature| {
            let parameters = signature["parameters"].as_array().map(|parameters| {
                parameters
                    .iter()
                    .filter_map(|parameter| {
                        let label = match &parameter["label"] {
                            Value::String(name) => lsp_types::ParameterLabel::Simple(name.clone()),
                            Value::Array(offsets) => lsp_types::ParameterLabel::LabelOffsets([offsets.first()?.as_u64()? as u32, offsets.get(1)?.as_u64()? as u32]),
                            _ => return None,
                        };
                        Some(lsp_types::ParameterInformation { label, documentation: documentation(&parameter["documentation"]) })
                    })
                    .collect()
            });
            Some(SignatureInformation {
                label: signature["label"].as_str()?.to_owned(),
                documentation: documentation(&signature["documentation"]),
                parameters,
                active_parameter: signature["activeParameter"].as_u64().map(|index| index as u32),
            })
        })
        .collect();
    (!signatures.is_empty()).then(|| SignatureHelp {
        signatures,
        active_signature: answer["activeSignature"].as_u64().map(|index| index as u32),
        active_parameter: answer["activeParameter"].as_u64().map(|index| index as u32),
    })
}

/// The extensions' parameter hint for the function being typed at `position`.
pub(crate) fn host_signature_help(path: &PathBuf, position: Position, trigger: Option<char>) -> Option<SignatureHelp> {
    let answers = ask_host_within(path, ProviderKind::SignatureHelp, WAIT, |features, handle, uri| features.signature_help(handle, uri, position.line, position.character, trigger));
    answers.iter().find_map(signature_help)
}

/// Runs a command an extension's code action carries.
fn run_host_command(id: &str, arguments: &[Value]) {
    let Some(linked) = app_host().linked().filter(|linked| linked.is_running()) else { return };
    let mut call = vec![json!(id)];
    call.extend(arguments.iter().cloned());
    let call_id = linked.handle.allocate_call_id();
    linked.handle.send_call(call_id, "ExtHostCommands", "$executeContributedCommand", serde_json::to_vec(&call).unwrap_or_default(), COMMAND_TIMEOUT, Box::new(|_| {}));
}

pub(crate) struct HostCodeActions {
    pub path: PathBuf,
    pub pane: WeakEntity<EditorPane>,
}

impl CodeActionProvider for HostCodeActions {
    fn id(&self) -> SharedString {
        "mirai-extensions".into()
    }

    fn code_actions(&self, state: Entity<EditorState>, range: std::ops::Range<usize>, _: &mut Window, cx: &mut App) -> Task<anyhow::Result<Vec<CodeAction>>> {
        let text = state.read(cx).text().clone();
        let (start, end) = (text.offset_to_position(range.start), text.offset_to_position(range.end));
        let path = self.path.clone();
        cx.background_spawn(async move {
            let answers = ask_host_within(&path, ProviderKind::CodeActions, WAIT, |features, handle, uri| features.code_actions(handle, uri, (start.line, start.character), (end.line, end.character)));
            Ok(answers.iter().flat_map(code_actions).collect())
        })
    }

    fn perform_code_action(&self, _: Entity<EditorState>, action: CodeAction, _: bool, window: &mut Window, cx: &mut App) -> Task<anyhow::Result<()>> {
        if let Some(edit) = action.edit.clone() {
            let pane = self.pane.clone();
            window.defer(cx, move |window, cx| {
                pane.update(cx, |pane, cx| pane.apply_workspace_edit(edit, window, cx)).ok();
            });
        }
        if let Some(command) = action.data.as_ref().map(|data| &data[HOST_COMMAND]).filter(|command| !command.is_null()) {
            let arguments = command["arguments"].as_array().cloned().unwrap_or_default();
            if let Some(id) = command["id"].as_str() {
                run_host_command(id, &arguments);
            }
        }
        Task::ready(Ok(()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn actions_keep_edits_and_commands_and_drop_disabled_ones() {
        let range = json!({ "startLineNumber": 1, "startColumn": 1, "endLineNumber": 1, "endColumn": 4 });
        let answer = json!({ "cacheId": 1, "actions": [
            { "title": "Fix this", "kind": "quickfix", "isPreferred": true, "edit": { "edits": [{ "resource": { "scheme": "file", "path": "/c:/p/a.js" }, "textEdit": { "range": range, "text": "let" } }] } },
            { "title": "Fix all", "command": { "id": "eslint.executeAutofix", "arguments": [1] } },
            { "title": "Off", "disabled": "no", "command": { "id": "x" } },
            { "title": "Nothing" }
        ] });
        let actions = code_actions(&answer);
        assert_eq!(actions.len(), 2);
        assert!(actions[0].edit.is_some() && actions[0].is_preferred == Some(true));
        assert_eq!(actions[1].command.as_ref().unwrap().command, "eslint.executeAutofix");
        assert_eq!(actions[1].data.as_ref().unwrap()[HOST_COMMAND]["id"], "eslint.executeAutofix");
    }

    #[::core::prelude::v1::test]
    fn signature_help_reads_markdown_documentation_and_offsets() {
        let answer = json!({ "activeSignature": 0, "activeParameter": 1, "signatures": [
            { "label": "f(a, b)", "documentation": { "value": "Does f" }, "parameters": [{ "label": [2, 3] }, { "label": "b" }] }
        ] });
        let help = signature_help(&answer).unwrap();
        assert_eq!(help.active_parameter, Some(1));
        let view = crate::signature_help::view_of(&help).unwrap();
        assert_eq!(&view.label[view.active.unwrap()], "b");
        assert_eq!(view.documentation.as_deref(), Some("Does f"));
        assert!(signature_help(&json!({ "signatures": [] })).is_none());
    }
}
