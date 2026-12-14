use super::*;

impl LspClient {
    /// `trigger_character` is set when a symbol like `.` opened the menu.
    pub fn completion(&self, path: &Path, position: Position, trigger_character: Option<char>) -> Result<Option<CompletionResponse>, String> {
        let context = match trigger_character {
            Some(character) => json!({ "triggerKind": 2, "triggerCharacter": character.to_string() }),
            None => json!({ "triggerKind": 1 }),
        };
        let mut params = position_params(path, position);
        params["context"] = context;
        parse_reply(self.request("textDocument/completion", params)?)
    }

    pub fn hover(&self, path: &Path, position: Position) -> Result<Option<Hover>, String> {
        parse_reply(self.request("textDocument/hover", position_params(path, position))?)
    }

    /// `trigger_character` is set when a character like `(` opened the hint.
    pub fn signature_help(&self, path: &Path, position: Position, trigger_character: Option<char>) -> Result<Option<lsp_types::SignatureHelp>, String> {
        let context = match trigger_character {
            Some(character) => json!({ "triggerKind": 2, "triggerCharacter": character.to_string() }),
            None => json!({ "triggerKind": 1 }),
        };
        let mut params = position_params(path, position);
        params["context"] = context;
        parse_reply(self.request("textDocument/signatureHelp", params)?)
    }

    pub fn document_symbols(&self, path: &Path) -> Result<Option<lsp_types::DocumentSymbolResponse>, String> {
        let params = json!({ "textDocument": { "uri": path_to_uri(&normalize_path(path)) } });
        parse_reply(self.request("textDocument/documentSymbol", params)?)
    }

    /// Inlay hints for `range`; a null answer means no hints.
    pub fn inlay_hints(&self, path: &Path, range: lsp_types::Range) -> Result<Vec<lsp_types::InlayHint>, String> {
        let params = json!({
            "textDocument": { "uri": path_to_uri(&normalize_path(path)) },
            "range": range,
        });
        let hints: Option<Vec<lsp_types::InlayHint>> = parse_reply(self.request("textDocument/inlayHint", params)?)?;
        Ok(hints.unwrap_or_default())
    }

    pub fn format_document(&self, path: &Path, tab_size: u32, insert_spaces: bool) -> Result<Vec<lsp_types::TextEdit>, String> {
        let params = json!({
            "textDocument": { "uri": path_to_uri(&normalize_path(path)) },
            "options": { "tabSize": tab_size, "insertSpaces": insert_spaces },
        });
        let edits: Option<Vec<lsp_types::TextEdit>> = parse_reply(self.request("textDocument/formatting", params)?)?;
        Ok(edits.unwrap_or_default())
    }

    pub fn format_range(&self, path: &Path, range: Range, tab_size: u32, insert_spaces: bool) -> Result<Vec<lsp_types::TextEdit>, String> {
        let params = json!({
            "textDocument": { "uri": path_to_uri(&normalize_path(path)) },
            "range": range,
            "options": { "tabSize": tab_size, "insertSpaces": insert_spaces },
        });
        let edits: Option<Vec<lsp_types::TextEdit>> = parse_reply(self.request("textDocument/rangeFormatting", params)?)?;
        Ok(edits.unwrap_or_default())
    }

    pub fn definition(&self, path: &Path, position: Position) -> Result<Vec<LocationLink>, String> {
        let response: Option<GotoDefinitionResponse> = parse_reply(self.request("textDocument/definition", position_params(path, position))?)?;
        Ok(match response {
            None => Vec::new(),
            Some(GotoDefinitionResponse::Link(links)) => links,
            Some(GotoDefinitionResponse::Scalar(location)) => vec![link_from_location(location)],
            Some(GotoDefinitionResponse::Array(locations)) => locations.into_iter().map(link_from_location).collect(),
        })
    }

    pub fn references(&self, path: &Path, position: Position) -> Result<Vec<Location>, String> {
        let mut params = position_params(path, position);
        params["context"] = json!({ "includeDeclaration": true });
        let locations: Option<Vec<Location>> = parse_reply(self.request("textDocument/references", params)?)?;
        Ok(locations.unwrap_or_default())
    }

    pub fn rename(&self, path: &Path, position: Position, new_name: &str) -> Result<Option<WorkspaceEdit>, String> {
        let mut params = position_params(path, position);
        params["newName"] = json!(new_name);
        parse_reply(self.request("textDocument/rename", params)?)
    }

    /// Code actions for `range`, offered with the diagnostics the server published inside it.
    /// Plain commands are left out: only actions that change text are useful here.
    pub fn code_actions(&self, path: &Path, range: Range) -> Result<Vec<CodeAction>, String> {
        let diagnostics: Vec<Diagnostic> = self.diagnostics(path).into_iter().filter(|item| ranges_touch(&item.range, &range)).collect();
        let params = json!({
            "textDocument": { "uri": path_to_uri(&normalize_path(path)) },
            "range": range,
            "context": { "diagnostics": diagnostics },
        });
        let reply: Option<Vec<CodeActionOrCommand>> = parse_reply(self.request("textDocument/codeAction", params)?)?;
        let actions = reply.unwrap_or_default().into_iter().filter_map(|entry| match entry {
            CodeActionOrCommand::CodeAction(action) => Some(action),
            CodeActionOrCommand::Command(_) => None,
        });
        Ok(actions.collect())
    }

    /// Some servers send an action without its edit and fill it in on request.
    pub fn resolve_code_action(&self, action: &CodeAction) -> Result<CodeAction, String> {
        let reply = self.request("codeAction/resolve", json!(action))?;
        serde_json::from_value(reply).map_err(|error| format!("unexpected answer: {error}"))
    }

    /// Fills in the documentation of a completion item; the server sends it only on resolve.
    pub fn resolve_completion(&self, item: &lsp_types::CompletionItem) -> Result<lsp_types::CompletionItem, String> {
        let reply = self.request("completionItem/resolve", json!(item))?;
        serde_json::from_value(reply).map_err(|error| format!("unexpected answer: {error}"))
    }

    /// Bumps each time the server publishes for `path`; 0 until it does.
    pub fn diagnostics_revision(&self, path: &Path) -> u64 {
        self.diagnostics.lock_safe().get(&normalize_path(path)).map_or(0, |published| published.revision)
    }

    pub fn diagnostics(&self, path: &Path) -> Vec<Diagnostic> {
        self.diagnostics.lock_safe().get(&normalize_path(path)).map(|published| published.items.clone()).unwrap_or_default()
    }
}
