//! `ExtHostLanguageFeatures.$provideDocumentFormattingEdits` without waiting: the edits arrive on a receiver.
//! Waiting edits are flushed first, the call times out after 3 s, and a newer request for the same document
//! cancels the older one in the host.

use std::collections::HashMap;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use anyhow::anyhow;
use serde_json::Value;

use crate::docs::sync::DocumentSync;
use crate::docs::uri::DocUri;
use crate::pending::CallId;
use crate::rpc::Reply;
use crate::session::CallResult;
use crate::supervisor::HostHandle;

pub const FORMAT_TIMEOUT: Duration = Duration::from_secs(3);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FormattingOptions {
    pub tab_size: u32,
    pub insert_spaces: bool,
}

/// Zero-based line and UTF-16 character.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Position {
    pub line: u32,
    pub character: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Range {
    pub start: Position,
    pub end: Position,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextEdit {
    pub range: Range,
    pub text: String,
}

pub type FormatReply = Receiver<anyhow::Result<Vec<TextEdit>>>;

#[derive(Clone)]
pub struct Formatting {
    host: HostHandle,
    docs: DocumentSync,
    in_flight: Arc<Mutex<HashMap<String, CallId>>>,
    trace: bool,
}

impl Formatting {
    pub fn new(host: HostHandle, docs: DocumentSync) -> Self {
        Formatting { host, docs, in_flight: Arc::default(), trace: std::env::var_os("MIRAI_EXTHOST_TRACE").is_some() }
    }

    /// Formats the document with the formatter registered as `provider_handle`. `version_id` is the editor's version
    /// of the text; an older or newer copy in the host fails the request.
    pub fn format_document(&self, provider_handle: u64, uri: &DocUri, options: FormattingOptions, version_id: u64) -> FormatReply {
        self.call("$provideDocumentFormattingEdits", format_arguments(provider_handle, uri, None, options), uri, version_id)
    }

    /// Formats only `range` (Format Selection, format on paste) with a range formatter.
    pub fn format_range(&self, provider_handle: u64, uri: &DocUri, range: Range, options: FormattingOptions, version_id: u64) -> FormatReply {
        self.call("$provideDocumentRangeFormattingEdits", format_arguments(provider_handle, uri, Some(range), options), uri, version_id)
    }

    fn call(&self, method: &'static str, arguments: Vec<u8>, uri: &DocUri, version_id: u64) -> FormatReply {
        let (sender, receiver) = channel();
        let key = uri.key();
        if self.docs.version_id(&key) != Some(version_id) {
            let _ = sender.send(Err(anyhow!("the host does not have version {version_id} of {key}")));
            return receiver;
        }
        self.docs.flush(&key);
        let id = self.host.allocate_call_id();
        if let Some(older) = self.in_flight.lock().unwrap().insert(key.clone(), id) {
            self.host.cancel(older);
        }
        let started = Instant::now();
        let finish = self.finisher(key, id, sender, started);
        self.host.send_call(id, "ExtHostLanguageFeatures", method, arguments, FORMAT_TIMEOUT, finish);
        receiver
    }

    fn finisher(&self, key: String, id: CallId, sender: Sender<anyhow::Result<Vec<TextEdit>>>, started: Instant) -> Box<dyn FnOnce(CallResult) + Send> {
        let in_flight = self.in_flight.clone();
        let trace = self.trace;
        Box::new(move |result| {
            let rpc = started.elapsed();
            let mut in_flight = in_flight.lock().unwrap();
            if in_flight.get(&key) == Some(&id) {
                in_flight.remove(&key);
            }
            drop(in_flight);
            let edits = parse_edits(result);
            if trace {
                eprintln!("format took {:.1} ms (rpc {:.1})", started.elapsed().as_secs_f64() * 1000.0, rpc.as_secs_f64() * 1000.0);
            }
            let _ = sender.send(edits);
        })
    }
}

fn format_arguments(provider_handle: u64, uri: &DocUri, range: Option<Range>, options: FormattingOptions) -> Vec<u8> {
    let mut out = Vec::with_capacity(256);
    out.push(b'[');
    out.extend_from_slice(provider_handle.to_string().as_bytes());
    out.push(b',');
    uri.write_json(&mut out);
    if let Some(range) = range {
        // An `IRange`: 1-based lines and columns.
        let dto = format!(
            ",{{\"startLineNumber\":{},\"startColumn\":{},\"endLineNumber\":{},\"endColumn\":{}}}",
            range.start.line + 1,
            range.start.character + 1,
            range.end.line + 1,
            range.end.character + 1
        );
        out.extend_from_slice(dto.as_bytes());
    }
    let indent = format!(",{{\"tabSize\":{0},\"indentSize\":{0},\"insertSpaces\":{1}}}]", options.tab_size, options.insert_spaces);
    out.extend_from_slice(indent.as_bytes());
    out
}

fn parse_edits(result: CallResult) -> anyhow::Result<Vec<TextEdit>> {
    match result {
        CallResult::Ok(Reply::Empty) => Ok(Vec::new()),
        CallResult::Ok(Reply::Json(Value::Array(items))) => items.iter().map(parse_edit).collect(),
        CallResult::Ok(Reply::Json(Value::Null)) => Ok(Vec::new()),
        CallResult::Ok(_) => Err(anyhow!("the formatter answered with something that is not a list of edits")),
        CallResult::Err(error) => Err(anyhow!("formatting failed: {}", error.as_ref().and_then(|error| error["message"].as_str()).unwrap_or("no message"))),
    }
}

/// An `ITextEdit` DTO: `{ range: { startLineNumber, startColumn, endLineNumber, endColumn }, text }`, 1-based.
fn parse_edit(edit: &Value) -> anyhow::Result<TextEdit> {
    let number = |key: &str| edit["range"][key].as_u64().and_then(|value| u32::try_from(value).ok()).map(|value| value.saturating_sub(1)).ok_or_else(|| anyhow!("an edit has no {key}"));
    let range = Range {
        start: Position { line: number("startLineNumber")?, character: number("startColumn")? },
        end: Position { line: number("endLineNumber")?, character: number("endColumn")? },
    };
    let text = edit["text"].as_str().unwrap_or_default().to_owned();
    Ok(TextEdit { range, text })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::supervisor::Command;
    use serde_json::json;

    const OPTIONS: FormattingOptions = FormattingOptions { tab_size: 4, insert_spaces: true };

    fn open_document(host: &HostHandle, uri: &DocUri) -> Formatting {
        let docs = DocumentSync::new(host.clone());
        docs.open(uri.clone(), "javascript", "a", 1, false);
        Formatting::new(host.clone(), docs)
    }

    #[test]
    fn a_newer_request_cancels_the_older_one() {
        let (host, commands) = HostHandle::detached();
        let uri = DocUri::file("/a.js");
        let formatting = open_document(&host, &uri);
        let _first = formatting.format_document(7, &uri, OPTIONS, 1);
        let _second = formatting.format_document(7, &uri, OPTIONS, 1);
        let calls: Vec<Command> = commands.try_iter().filter(|command| matches!(command, Command::Call(_) | Command::Cancel(_))).collect();
        let [Command::Call(first), Command::Cancel(cancelled), Command::Call(second)] = &calls[..] else { panic!("expected call, cancel, call") };
        assert_eq!(*cancelled, first.id);
        assert_ne!(first.id, second.id);
        assert_eq!(first.method, "$provideDocumentFormattingEdits");
        let args: Value = serde_json::from_slice(&second.args_json).unwrap();
        assert_eq!(args[0], 7);
        assert_eq!(args[2], json!({ "tabSize": 4, "indentSize": 4, "insertSpaces": true }));
    }

    #[test]
    fn a_reply_becomes_zero_based_edits_and_clears_the_slot() {
        let (host, commands) = HostHandle::detached();
        let uri = DocUri::file("/a.js");
        let formatting = open_document(&host, &uri);
        let receiver = formatting.format_document(7, &uri, OPTIONS, 1);
        let Some(Command::Call(request)) = commands.try_iter().find(|command| matches!(command, Command::Call(_))) else { panic!("no call") };
        let reply = json!([{ "range": { "startLineNumber": 1, "startColumn": 1, "endLineNumber": 3, "endColumn": 5 }, "text": "x" }]);
        (request.reply)(CallResult::Ok(Reply::Json(reply)));
        let edits = receiver.try_recv().unwrap().unwrap();
        assert_eq!(edits, [TextEdit { range: Range { start: Position { line: 0, character: 0 }, end: Position { line: 2, character: 4 } }, text: "x".into() }]);
        assert!(formatting.in_flight.lock().unwrap().is_empty());
    }

    #[test]
    fn an_old_version_fails_without_a_call() {
        let (host, commands) = HostHandle::detached();
        let uri = DocUri::file("/a.js");
        let formatting = open_document(&host, &uri);
        let receiver = formatting.format_document(7, &uri, OPTIONS, 5);
        assert!(receiver.try_recv().unwrap().is_err());
        assert!(!commands.try_iter().any(|command| matches!(command, Command::Call(_))));
    }

    #[test]
    fn a_failed_call_is_an_error() {
        assert!(parse_edits(CallResult::Err(Some(json!({ "message": "boom" })))).is_err());
        assert!(parse_edits(CallResult::Ok(Reply::Empty)).unwrap().is_empty());
    }
}
