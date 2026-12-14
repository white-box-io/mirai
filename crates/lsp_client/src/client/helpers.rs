use super::*;

impl Drop for LspClient {
    fn drop(&mut self) {
        if let Ok(process) = self.process.get_mut() {
            let _ = process.kill();
        }
    }
}

pub(super) fn spawn_reader(client: Weak<LspClient>, stdout: std::process::ChildStdout) {
    std::thread::spawn(move || {
        let mut reader = BufReader::new(stdout);
        while let Ok(Some(message)) = read_message(&mut reader) {
            let Some(client) = client.upgrade() else { return };
            let handled = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| client.handle_incoming(message)));
            if handled.is_err() {
                eprintln!("lsp {}: a message handler panicked; message skipped", client.name);
            }
        }
        if let Some(client) = client.upgrade() {
            client.fail_all_requests();
        }
    });
}

/// Adds `message` unless the queue already holds `limit` messages. Returns whether it was added.
pub(super) fn push_bounded(queue: &mut Vec<Value>, message: Value, limit: usize) -> bool {
    if queue.len() >= limit {
        return false;
    }
    queue.push(message);
    true
}

pub(super) fn open_log_file(name: &str) -> Stdio {
    let folder = paths::mirai_dir().join("logs");
    let opened = std::fs::create_dir_all(&folder)
        .and_then(|()| std::fs::OpenOptions::new().create(true).append(true).open(folder.join(format!("lsp-{name}.log"))));
    opened.map(Stdio::from).unwrap_or_else(|_| Stdio::null())
}

pub(super) fn notification(method: &str, params: Value) -> Value {
    json!({ "jsonrpc": "2.0", "method": method, "params": params })
}

pub(super) fn position_params(path: &Path, position: Position) -> Value {
    json!({
        "textDocument": { "uri": path_to_uri(&normalize_path(path)) },
        "position": { "line": position.line, "character": position.character },
    })
}

pub(super) fn parse_reply<T: serde::de::DeserializeOwned>(reply: Value) -> Result<Option<T>, String> {
    serde_json::from_value(reply).map_err(|error| format!("unexpected answer: {error}"))
}

/// True when the two ranges share a position (an empty range at an edge counts).
pub(crate) fn ranges_touch(first: &Range, second: &Range) -> bool {
    first.start <= second.end && second.start <= first.end
}

pub(super) fn link_from_location(location: lsp_types::Location) -> LocationLink {
    LocationLink {
        origin_selection_range: None,
        target_uri: location.uri,
        target_range: location.range,
        target_selection_range: location.range,
    }
}

pub(super) fn inlay_hint_provider_present(answer: &Value) -> bool {
    answer.pointer("/capabilities/inlayHintProvider").is_some_and(|provider| provider != &Value::Bool(false))
}

pub(super) fn initialize_params(root: &Path) -> Value {
    let root_uri = path_to_uri(root);
    let folder_name = root.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
    json!({
        "processId": std::process::id(),
        "clientInfo": { "name": "Mirai" },
        "rootUri": root_uri,
        "workspaceFolders": [{ "uri": root_uri, "name": folder_name }],
        "capabilities": {
            "general": { "positionEncodings": ["utf-16"] },
            "workspace": { "workspaceFolders": true, "configuration": true },
            "textDocument": {
                "synchronization": { "didSave": true },
                "completion": { "completionItem": { "snippetSupport": true, "documentationFormat": ["markdown", "plaintext"] } },
                "hover": { "contentFormat": ["markdown", "plaintext"] },
                "signatureHelp": {
                    "signatureInformation": {
                        "documentationFormat": ["markdown", "plaintext"],
                        "parameterInformation": { "labelOffsetSupport": true },
                    },
                },
                "definition": { "linkSupport": true },
                "references": {},
                "rename": { "prepareSupport": false },
                "formatting": {},
                "rangeFormatting": {},
                "codeAction": {
                    "codeActionLiteralSupport": { "codeActionKind": { "valueSet": ["quickfix", "refactor", "source"] } },
                    "resolveSupport": { "properties": ["edit"] },
                },
                "publishDiagnostics": { "relatedInformation": true },
                "inlayHint": { "dynamicRegistration": false },
            },
        },
    })
}
