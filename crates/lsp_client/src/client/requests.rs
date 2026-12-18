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

    pub fn workspace_symbols(&self, query: &str) -> Result<Vec<super::super::workspace_symbols::WorkspaceSymbolHit>, String> {
        if !self.workspace_symbols.load(std::sync::atomic::Ordering::SeqCst) {
            return Ok(Vec::new());
        }
        crate::workspace_symbols::request(self, query)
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

    /// Colours written in the file (CSS `#fff`, `rgb(...)`), for the swatches.
    pub fn document_colors(&self, path: &Path) -> Result<Vec<lsp_types::ColorInformation>, String> {
        let params = json!({ "textDocument": { "uri": path_to_uri(&normalize_path(path)) } });
        let colors: Option<Vec<lsp_types::ColorInformation>> = parse_reply(self.request("textDocument/documentColor", params)?)?;
        Ok(colors.unwrap_or_default())
    }

    /// Semantic tokens for the whole file, encoded with the server's legend (`semantic_legend`).
    /// Uses `full` when the server has it, else a `range` over `whole`.
    pub fn semantic_tokens(&self, path: &Path, whole: Range) -> Result<Option<lsp_types::SemanticTokens>, String> {
        let uri = path_to_uri(&normalize_path(path));
        let reply = if self.semantic_full.load(std::sync::atomic::Ordering::SeqCst) {
            self.request("textDocument/semanticTokens/full", json!({ "textDocument": { "uri": uri } }))?
        } else {
            self.request("textDocument/semanticTokens/range", json!({ "textDocument": { "uri": uri }, "range": whole }))?
        };
        let result: Option<lsp_types::SemanticTokensResult> = parse_reply(reply)?;
        Ok(result.and_then(|result| match result {
            lsp_types::SemanticTokensResult::Tokens(tokens) => Some(tokens),
            lsp_types::SemanticTokensResult::Partial(_) => None,
        }))
    }

    /// Code lenses for the file (like "5 references"); some come without a command until resolved.
    pub fn code_lenses(&self, path: &Path) -> Result<Vec<lsp_types::CodeLens>, String> {
        let params = json!({ "textDocument": { "uri": path_to_uri(&normalize_path(path)) } });
        let lenses: Option<Vec<lsp_types::CodeLens>> = parse_reply(self.request("textDocument/codeLens", params)?)?;
        Ok(lenses.unwrap_or_default())
    }

    pub fn resolve_code_lens(&self, lens: &lsp_types::CodeLens) -> Result<lsp_types::CodeLens, String> {
        let reply = self.request("codeLens/resolve", json!(lens))?;
        serde_json::from_value(reply).map_err(|error| format!("unexpected answer: {error}"))
    }

    /// The function or method at `position`, as the root of a call hierarchy.
    pub fn prepare_call_hierarchy(&self, path: &Path, position: Position) -> Result<Vec<lsp_types::CallHierarchyItem>, String> {
        let items: Option<Vec<lsp_types::CallHierarchyItem>> = parse_reply(self.request("textDocument/prepareCallHierarchy", position_params(path, position))?)?;
        Ok(items.unwrap_or_default())
    }

    /// Who calls `item`.
    pub fn incoming_calls(&self, item: &lsp_types::CallHierarchyItem) -> Result<Vec<lsp_types::CallHierarchyIncomingCall>, String> {
        let calls: Option<Vec<lsp_types::CallHierarchyIncomingCall>> = parse_reply(self.request("callHierarchy/incomingCalls", json!({ "item": item }))?)?;
        Ok(calls.unwrap_or_default())
    }

    /// The class or interface at `position`, as the root of a type hierarchy.
    pub fn prepare_type_hierarchy(&self, path: &Path, position: Position) -> Result<Vec<lsp_types::TypeHierarchyItem>, String> {
        let items: Option<Vec<lsp_types::TypeHierarchyItem>> = parse_reply(self.request("textDocument/prepareTypeHierarchy", position_params(path, position))?)?;
        Ok(items.unwrap_or_default())
    }

    /// The types `item` extends or implements.
    pub fn supertypes(&self, item: &lsp_types::TypeHierarchyItem) -> Result<Vec<lsp_types::TypeHierarchyItem>, String> {
        let items: Option<Vec<lsp_types::TypeHierarchyItem>> = parse_reply(self.request("typeHierarchy/supertypes", json!({ "item": item }))?)?;
        Ok(items.unwrap_or_default())
    }

    /// The types that extend or implement `item`.
    pub fn subtypes(&self, item: &lsp_types::TypeHierarchyItem) -> Result<Vec<lsp_types::TypeHierarchyItem>, String> {
        let items: Option<Vec<lsp_types::TypeHierarchyItem>> = parse_reply(self.request("typeHierarchy/subtypes", json!({ "item": item }))?)?;
        Ok(items.unwrap_or_default())
    }

    /// Bumps each time the server publishes for `path`; 0 until it does.
    pub fn diagnostics_revision(&self, path: &Path) -> u64 {
        self.diagnostics.lock_safe().get(&normalize_path(path)).map_or(0, |published| published.revision)
    }

    pub fn diagnostics(&self, path: &Path) -> Vec<Diagnostic> {
        self.diagnostics.lock_safe().get(&normalize_path(path)).map(|published| published.items.clone()).unwrap_or_default()
    }
}
