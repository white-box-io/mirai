//! The symbols (functions, classes, ...) of one file: from a language server when attached, else a line scan.

use lsp_client::LspClient;
use lsp_types::{DocumentSymbol, DocumentSymbolResponse, SymbolKind};
use std::path::{Path, PathBuf};
use std::sync::Arc;

const MAX_DEPTH: u8 = 4;
const MODIFIERS: [&str; 14] = ["pub", "export", "default", "async", "static", "public", "private", "protected", "abstract", "final", "unsafe", "extern", "declare", "readonly"];
const KEYWORDS: [(&str, &str); 14] = [
    ("fn", "function"),
    ("function", "function"),
    ("def", "function"),
    ("func", "function"),
    ("struct", "struct"),
    ("enum", "enum"),
    ("trait", "interface"),
    ("interface", "interface"),
    ("class", "class"),
    ("mod", "module"),
    ("module", "module"),
    ("namespace", "module"),
    ("type", "type"),
    ("impl", "impl"),
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Symbol {
    pub name: String,
    pub kind: &'static str,
    /// 1-based.
    pub line: u32,
    pub depth: u8,
}

/// Everything needed to list a file's symbols off the UI thread.
pub struct SymbolJob {
    pub(crate) client: Option<Arc<LspClient>>,
    pub(crate) path: PathBuf,
    pub(crate) server_path: PathBuf,
    pub(crate) text: String,
}

impl SymbolJob {
    pub fn run(self) -> Vec<Symbol> {
        if let Some(client) = &self.client {
            client.sync_document(&self.server_path, &self.text);
            if let Ok(Some(response)) = client.document_symbols(&self.server_path) {
                let symbols = from_response(response);
                if !symbols.is_empty() {
                    return symbols;
                }
            }
        }
        // An extension's outline (PHP Tools, Intelephense, MuleSoft, ...) before Mirai's own tree-sitter one.
        if let Some(nested) = crate::host_hints::host_document_symbols(&self.path) {
            let symbols = from_response(DocumentSymbolResponse::Nested(nested));
            if !symbols.is_empty() {
                return symbols;
            }
        }
        crate::tree_symbols::list(&self.path, &self.text).unwrap_or_else(|| scan_text(&self.path, &self.text))
    }
}

fn from_response(response: DocumentSymbolResponse) -> Vec<Symbol> {
    let mut symbols = Vec::new();
    match response {
        DocumentSymbolResponse::Nested(nested) => nested.iter().for_each(|symbol| push_nested(symbol, 0, &mut symbols)),
        DocumentSymbolResponse::Flat(flat) => {
            for symbol in flat {
                symbols.push(Symbol { name: symbol.name, kind: kind_label(symbol.kind), line: symbol.location.range.start.line + 1, depth: 0 });
            }
        }
    }
    symbols.sort_by_key(|symbol| symbol.line);
    symbols
}

fn push_nested(symbol: &DocumentSymbol, depth: u8, symbols: &mut Vec<Symbol>) {
    symbols.push(Symbol { name: symbol.name.clone(), kind: kind_label(symbol.kind), line: symbol.selection_range.start.line + 1, depth: depth.min(MAX_DEPTH) });
    for child in symbol.children.iter().flatten() {
        push_nested(child, depth + 1, symbols);
    }
}

fn kind_label(kind: SymbolKind) -> &'static str {
    match kind {
        SymbolKind::FUNCTION | SymbolKind::CONSTRUCTOR => "function",
        SymbolKind::METHOD => "method",
        SymbolKind::CLASS => "class",
        SymbolKind::STRUCT => "struct",
        SymbolKind::ENUM => "enum",
        SymbolKind::INTERFACE => "interface",
        SymbolKind::MODULE | SymbolKind::NAMESPACE | SymbolKind::PACKAGE => "module",
        SymbolKind::FIELD | SymbolKind::PROPERTY => "field",
        SymbolKind::CONSTANT => "constant",
        SymbolKind::VARIABLE => "variable",
        SymbolKind::TYPE_PARAMETER => "type",
        _ => "symbol",
    }
}

/// A plain line scan: good enough for Rust, JS/TS, PHP, Python, Go, Java and Markdown headings.
pub fn scan_text(path: &Path, text: &str) -> Vec<Symbol> {
    let markdown = path.extension().is_some_and(|extension| extension == "md" || extension == "markdown");
    let mut symbols = Vec::new();
    for (index, line) in text.lines().enumerate() {
        let found = if markdown { heading_symbol(line) } else { code_symbol(line) };
        if let Some((name, kind, depth)) = found {
            symbols.push(Symbol { name, kind, line: index as u32 + 1, depth });
        }
    }
    symbols
}

fn heading_symbol(line: &str) -> Option<(String, &'static str, u8)> {
    let level = line.chars().take_while(|character| *character == '#').count();
    let title = line[level..].trim();
    (level > 0 && level <= 6 && line[level..].starts_with(' ') && !title.is_empty()).then(|| (title.to_string(), "heading", (level as u8 - 1).min(MAX_DEPTH)))
}

fn code_symbol(line: &str) -> Option<(String, &'static str, u8)> {
    let trimmed = line.trim_start();
    if trimmed.starts_with("//") || trimmed.starts_with('*') || trimmed.starts_with('#') {
        return None;
    }
    let indent: usize = line[..line.len() - trimmed.len()].chars().map(|character| if character == '\t' { 4 } else { 1 }).sum();
    let mut rest = strip_modifiers(trimmed);
    let (keyword, kind) = KEYWORDS.iter().find(|(keyword, _)| rest.strip_prefix(keyword).is_some_and(|after| after.starts_with(' ') || after.starts_with('*')))?;
    rest = rest[keyword.len()..].trim_start_matches(['*', ' ']);
    let name = if *keyword == "impl" { rest.split('{').next().unwrap_or("").trim().to_string() } else { identifier_at_start(rest) };
    (!name.is_empty()).then(|| (name, *kind, ((indent / 4) as u8).min(MAX_DEPTH)))
}

fn strip_modifiers(mut text: &str) -> &str {
    loop {
        let before = text;
        for modifier in MODIFIERS {
            if let Some(after) = text.strip_prefix(modifier) {
                if after.starts_with(' ') {
                    text = after.trim_start();
                } else if modifier == "pub" && after.starts_with('(') {
                    text = after.split_once(')').map_or(after, |(_, tail)| tail).trim_start();
                }
            }
        }
        if text == before {
            return text;
        }
    }
}

fn identifier_at_start(text: &str) -> String {
    text.chars().take_while(|character| character.is_alphanumeric() || *character == '_' || *character == '$').collect()
}

impl crate::EditorPane {
    /// The shown file's text and server, copied so symbols can be listed in the background.
    pub fn symbol_job(&self, cx: &gpui_kit::App) -> Option<SymbolJob> {
        let file = self.files.get(self.active).filter(|file| !file.read_only && !file.is_media())?;
        let client = file.server.as_ref().filter(|server| server.client.is_alive()).map(|server| server.client.clone());
        Some(SymbolJob { client, path: file.path.clone(), server_path: file.server_path.borrow().clone(), text: file.editor.read(cx).value().to_string() })
    }

    /// (file, text length, 1-based cursor line) of the shown file: cheap to compare between frames.
    pub fn outline_stamp(&self, cx: &gpui_kit::App) -> Option<(PathBuf, usize, u32)> {
        let file = self.files.get(self.active).filter(|file| !file.read_only && !file.is_media())?;
        let editor = file.editor.read(cx);
        Some((file.path.clone(), editor.value().len(), editor.cursor_position().line + 1))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_rust_items_with_modifiers() {        let symbols = scan_text(Path::new("a.rs"), "pub struct Foo {\n}\nimpl Foo {\n    pub(crate) async fn run() {}\n}\n// fn nope\n");
        let found: Vec<_> = symbols.iter().map(|symbol| (symbol.name.as_str(), symbol.kind, symbol.line, symbol.depth)).collect();
        assert_eq!(found, vec![("Foo", "struct", 1, 0), ("Foo", "impl", 3, 0), ("run", "function", 4, 1)]);
    }

    #[test]
    fn finds_markdown_headings() {
        let symbols = scan_text(Path::new("a.md"), "# Title\ntext\n## Part\n");
        assert_eq!(symbols.len(), 2);
        assert_eq!(symbols[1].depth, 1);
    }
}
