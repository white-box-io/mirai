//! Completion, hover and go-to-definition from extensions: `ExtHostLanguageFeatures.$provideCompletionItems`,
//! `$provideHover` and `$provideDefinition`, answered on a receiver so the editor's background task can wait.
//! Positions are zero-based here and 1-based (`lineNumber`, `column`) on the wire.

use std::sync::mpsc::{Receiver, channel};
use std::time::Duration;

use anyhow::anyhow;
use serde_json::{Value, json};

use crate::docs::sync::DocumentSync;
use crate::docs::uri::DocUri;
use crate::rpc::Reply;
use crate::session::CallResult;
use crate::supervisor::HostHandle;

pub const FEATURE_TIMEOUT: Duration = Duration::from_secs(3);
/// References and rename may search the whole project, so they get longer.
pub const PROJECT_FEATURE_TIMEOUT: Duration = Duration::from_secs(15);

pub type FeatureReply = Receiver<anyhow::Result<Value>>;

#[derive(Clone)]
pub struct LanguageFeatures {
    host: HostHandle,
    docs: DocumentSync,
}

impl LanguageFeatures {
    pub fn new(host: HostHandle, docs: DocumentSync) -> Self {
        LanguageFeatures { host, docs }
    }

    /// `trigger`: the character that opened the list, none when asked for (Ctrl+Space or typing a word).
    pub fn completions(&self, handle: u64, uri: &DocUri, line: u32, character: u32, trigger: Option<char>) -> FeatureReply {
        let context = match trigger {
            Some(character) => json!({ "triggerKind": 1, "triggerCharacter": character.to_string() }),
            None => json!({ "triggerKind": 0 }),
        };
        self.call(uri, "$provideCompletionItems", json!([handle, uri_json(uri), position(line, character), context]))
    }

    pub fn hover(&self, handle: u64, uri: &DocUri, line: u32, character: u32) -> FeatureReply {
        self.call(uri, "$provideHover", json!([handle, uri_json(uri), position(line, character), null]))
    }

    pub fn definition(&self, handle: u64, uri: &DocUri, line: u32, character: u32) -> FeatureReply {
        self.call(uri, "$provideDefinition", json!([handle, uri_json(uri), position(line, character)]))
    }

    /// `$provideReferences(handle, resource, position, context)`: an array of `{ uri, range }`.
    pub fn references(&self, handle: u64, uri: &DocUri, line: u32, character: u32) -> FeatureReply {
        self.call_within(uri, "$provideReferences", json!([handle, uri_json(uri), position(line, character), { "includeDeclaration": true }]), PROJECT_FEATURE_TIMEOUT)
    }

    /// `$provideRenameEdits(handle, resource, position, newName)`: `{ edits: [{ resource, textEdit }], rejectReason? }`.
    pub fn rename(&self, handle: u64, uri: &DocUri, line: u32, character: u32, new_name: &str) -> FeatureReply {
        self.call_within(uri, "$provideRenameEdits", json!([handle, uri_json(uri), position(line, character), new_name]), PROJECT_FEATURE_TIMEOUT)
    }

    /// `$provideSignatureHelp(handle, resource, position, context)`: `{ signatures, activeSignature, activeParameter }`.
    pub fn signature_help(&self, handle: u64, uri: &DocUri, line: u32, character: u32, trigger: Option<char>) -> FeatureReply {
        let context = match trigger {
            Some(character) => json!({ "triggerKind": 2, "triggerCharacter": character.to_string(), "isRetrigger": false }),
            None => json!({ "triggerKind": 1, "isRetrigger": false }),
        };
        self.call(uri, "$provideSignatureHelp", json!([handle, uri_json(uri), position(line, character), context]))
    }

    /// `$provideCodeActions(handle, resource, range, context)`: `{ cacheId, actions: [{ title, edit?, command?, kind? }] }`.
    /// Lines and characters are zero-based, the end exclusive.
    pub fn code_actions(&self, handle: u64, uri: &DocUri, start: (u32, u32), end: (u32, u32)) -> FeatureReply {
        let range = json!({ "startLineNumber": start.0 + 1, "startColumn": start.1 + 1, "endLineNumber": end.0 + 1, "endColumn": end.1 + 1 });
        self.call(uri, "$provideCodeActions", json!([handle, uri_json(uri), range, { "trigger": 1 }]))
    }

    /// `$provideInlineCompletions(handle, resource, position, context)`: `{ pid, items: [{ insertText, range?, command? }] }`.
    /// The host keeps the list (and the commands its items carry) until `free_inline_completions`.
    pub fn inline_completions(&self, handle: u64, uri: &DocUri, line: u32, character: u32) -> FeatureReply {
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|elapsed| elapsed.as_millis() as u64).unwrap_or(0);
        // `InlineCompletionContext`: triggerKind 0 is Automatic (typing), 1 Explicit.
        let context = json!({
            "triggerKind": 0,
            "selectedSuggestionInfo": null,
            "includeInlineEdits": false,
            "includeInlineCompletions": true,
            "requestUuid": crate::generate_uuid(),
            "requestIssuedDateTime": now,
            "earliestShownDateTime": now,
        });
        self.call(uri, "$provideInlineCompletions", json!([handle, uri_json(uri), position(line, character), context]))
    }

    /// `$freeInlineCompletionsList(handle, pid, reason)`: the host forgets a list it returned. No answer is awaited.
    pub fn free_inline_completions(&self, handle: u64, pid: u64) {
        self.notify("$freeInlineCompletionsList", json!([handle, pid, { "kind": "other" }]));
    }

    /// `$provideCodeLenses(handle, resource)`: `{ cacheId, lenses: [{ cacheId, range, command? }] }`.
    pub fn code_lenses(&self, handle: u64, uri: &DocUri) -> FeatureReply {
        self.call(uri, "$provideCodeLenses", json!([handle, uri_json(uri)]))
    }

    /// `$resolveCodeLens(handle, lens)`: the lens with its command (title), or nothing.
    pub fn resolve_code_lens(&self, handle: u64, uri: &DocUri, lens: &Value) -> FeatureReply {
        self.call(uri, "$resolveCodeLens", json!([handle, lens]))
    }

    /// `$releaseCodeLenses(handle, cacheId)`: the host forgets a list of lenses. No answer is awaited.
    pub fn release_code_lenses(&self, handle: u64, cache_id: u64) {
        self.notify("$releaseCodeLenses", json!([handle, cache_id]));
    }

    /// `$provideInlayHints(handle, resource, range)`: `{ cacheId, hints: [{ label, position, kind? }] }`. Lines and
    /// characters are zero-based, the end exclusive.
    pub fn inlay_hints(&self, handle: u64, uri: &DocUri, start: (u32, u32), end: (u32, u32)) -> FeatureReply {
        let range = json!({ "startLineNumber": start.0 + 1, "startColumn": start.1 + 1, "endLineNumber": end.0 + 1, "endColumn": end.1 + 1 });
        self.call(uri, "$provideInlayHints", json!([handle, uri_json(uri), range]))
    }

    /// `$releaseInlayHints(handle, cacheId)`. No answer is awaited.
    pub fn release_inlay_hints(&self, handle: u64, cache_id: u64) {
        self.notify("$releaseInlayHints", json!([handle, cache_id]));
    }

    /// `$provideDocumentSymbols(handle, resource)`: `[{ name, detail, kind, range, selectionRange, children }]`.
    pub fn document_symbols(&self, handle: u64, uri: &DocUri) -> FeatureReply {
        self.call(uri, "$provideDocumentSymbols", json!([handle, uri_json(uri)]))
    }

    /// `$provideDocumentHighlights(handle, resource, position)`: `[{ range, kind }]`.
    pub fn document_highlights(&self, handle: u64, uri: &DocUri, line: u32, character: u32) -> FeatureReply {
        self.call(uri, "$provideDocumentHighlights", json!([handle, uri_json(uri), position(line, character)]))
    }

    /// `$provideDocumentLinks(handle, resource)`: `{ links: [{ range, url?, cacheId? }], cacheId? }`.
    pub fn document_links(&self, handle: u64, uri: &DocUri) -> FeatureReply {
        self.call(uri, "$provideDocumentLinks", json!([handle, uri_json(uri)]))
    }

    /// `$resolveDocumentLink(handle, cacheId)`: the link with its `url`, for providers that fill it in late.
    pub fn resolve_document_link(&self, handle: u64, uri: &DocUri, cache_id: &Value) -> FeatureReply {
        self.call(uri, "$resolveDocumentLink", json!([handle, cache_id]))
    }

    /// `$releaseDocumentLinks(handle, cacheId)`. No answer is awaited.
    pub fn release_document_links(&self, handle: u64, cache_id: u64) {
        self.notify("$releaseDocumentLinks", json!([handle, cache_id]));
    }

    /// A call whose answer nobody waits for.
    fn notify(&self, method: &'static str, args: Value) {
        let id = self.host.allocate_call_id();
        self.host.send_call(id, "ExtHostLanguageFeatures", method, serde_json::to_vec(&args).unwrap_or_default(), FEATURE_TIMEOUT, Box::new(|_| {}));
    }

    fn call(&self, uri: &DocUri, method: &'static str, args: Value) -> FeatureReply {
        self.call_within(uri, method, args, FEATURE_TIMEOUT)
    }

    fn call_within(&self, uri: &DocUri, method: &'static str, args: Value, timeout: Duration) -> FeatureReply {
        let (sender, receiver) = channel();
        let key = uri.key();
        if self.docs.version_id(&key).is_none() {
            let _ = sender.send(Err(anyhow!("the host does not have {key} open")));
            return receiver;
        }
        self.docs.flush(&key);
        let id = self.host.allocate_call_id();
        let finish = Box::new(move |result: CallResult| {
            let answer = match result {
                CallResult::Ok(Reply::Json(value)) => Ok(value),
                CallResult::Ok(_) => Ok(Value::Null),
                CallResult::Err(error) => Err(anyhow!("{}", error.as_ref().and_then(|error| error["message"].as_str()).unwrap_or("the extension failed"))),
            };
            let _ = sender.send(answer);
        });
        self.host.send_call(id, "ExtHostLanguageFeatures", method, serde_json::to_vec(&args).unwrap_or_default(), timeout, finish);
        receiver
    }
}

fn uri_json(uri: &DocUri) -> Value {
    let mut out = Vec::new();
    uri.write_json(&mut out);
    serde_json::from_slice(&out).unwrap_or(Value::Null)
}

fn position(line: u32, character: u32) -> Value {
    json!({ "lineNumber": line + 1, "column": character + 1 })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::supervisor::Command;

    #[test]
    fn completions_send_a_one_based_position_and_the_trigger() {
        let (host, commands) = HostHandle::detached();
        let docs = DocumentSync::new(host.clone());
        let uri = DocUri::file("/a.php");
        docs.open(uri.clone(), "php", "<?php $a", 1, false);
        let features = LanguageFeatures::new(host, docs);
        let receiver = features.completions(4, &uri, 0, 7, Some('$'));
        let Some(Command::Call(request)) = commands.try_iter().find(|command| matches!(command, Command::Call(_))) else { panic!("no call") };
        assert_eq!(request.method, "$provideCompletionItems");
        let args: Value = serde_json::from_slice(&request.args_json).unwrap();
        assert_eq!(args[2], json!({ "lineNumber": 1, "column": 8 }));
        assert_eq!(args[3], json!({ "triggerKind": 1, "triggerCharacter": "$" }));
        (request.reply)(CallResult::Ok(Reply::Json(json!({ "b": [] }))));
        assert_eq!(receiver.try_recv().unwrap().unwrap(), json!({ "b": [] }));
    }
}
