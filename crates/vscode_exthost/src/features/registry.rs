//! The formatters extensions register through MainThreadLanguageFeatures (extHost.protocol.ts):
//! `$registerDocumentFormattingSupport(handle, selector, extensionId, displayName)`,
//! `$registerRangeFormattingSupport(handle, selector, extensionId, displayName, supportsRanges)`, `$unregister(handle)`.

use std::sync::{Arc, Mutex};

use serde_json::Value;

use super::glob::glob_matches;
use crate::rpc::Arg;

pub type SharedRegistry = Arc<Mutex<FormatterRegistry>>;

/// Every MainThreadLanguageFeatures method `apply_host_call` takes.
const HOST_METHODS: [&str; 19] = [
    "$registerDocumentFormattingSupport",
    "$registerRangeFormattingSupport",
    "$registerCompletionsProvider",
    "$registerHoverProvider",
    "$registerDefinitionSupport",
    "$registerReferenceSupport",
    "$registerRenameSupport",
    "$registerSignatureHelpProvider",
    "$registerCodeActionSupport",
    "$registerQuickFixSupport",
    "$registerInlineCompletionsSupport",
    "$registerCodeLensSupport",
    "$registerInlayHintsProvider",
    "$registerDocumentSymbolProvider",
    "$registerDocumentHighlightProvider",
    "$registerDocumentLinkProvider",
    // An extension's code lenses or inlay hints changed: `$emit...Event(eventHandle)`.
    "$emitCodeLensEvent",
    "$emitInlayHintsEvent",
    "$unregister",
];

/// One entry of a document selector; every field it has must match.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct DocumentFilter {
    pub language: Option<String>,
    pub scheme: Option<String>,
    pub pattern: Option<String>,
}

impl DocumentFilter {
    fn matches(&self, language: &str, scheme: &str, path: &str) -> bool {
        let has_condition = self.language.is_some() || self.scheme.is_some() || self.pattern.is_some();
        has_condition
            && self.language.as_deref().is_none_or(|wanted| wanted == "*" || wanted == language)
            && self.scheme.as_deref().is_none_or(|wanted| wanted == "*" || wanted == scheme)
            && self.pattern.as_deref().is_none_or(|pattern| glob_matches(pattern, path))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FormatterKind {
    Document,
    Range,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Formatter {
    pub handle: u64,
    pub kind: FormatterKind,
    pub selector: Vec<DocumentFilter>,
    pub extension_id: String,
    pub display_name: Option<String>,
    /// `supportsRanges` of a range formatter: it can format several ranges in one call.
    pub supports_ranges: bool,
}

impl Formatter {
    pub fn selector_matches(&self, language: &str, scheme: &str, path: &str) -> bool {
        self.selector.iter().any(|filter| filter.matches(language, scheme, path))
    }
}

/// Language features other than formatting that an extension provides.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProviderKind {
    Completion,
    Hover,
    Definition,
    References,
    Rename,
    SignatureHelp,
    CodeActions,
    /// Ghost text after the caret (Windsurf / Codeium, Copilot-style AI extensions).
    InlineCompletion,
    /// Lines such as "3 references" or "Run test".
    CodeLens,
    InlayHints,
    /// The outline of a file.
    DocumentSymbols,
    /// The other uses of the symbol under the caret.
    DocumentHighlights,
    /// Ranges that open a file or address on Ctrl+click.
    DocumentLinks,
}

#[derive(Debug, Clone, PartialEq)]
pub struct LanguageProvider {
    pub handle: u64,
    pub kind: ProviderKind,
    pub selector: Vec<DocumentFilter>,
    /// Completion only: the characters that open the list.
    pub trigger_characters: Vec<String>,
    pub extension_id: String,
}

#[derive(Default)]
pub struct FormatterRegistry {
    formatters: Vec<Formatter>,
    providers: Vec<LanguageProvider>,
    /// Goes up on every registration change, so readers can skip work when nothing changed.
    version: u64,
    /// Goes up when an extension says its code lenses or inlay hints changed.
    hint_events: u64,
}

impl FormatterRegistry {
    /// Whether the host's `method` belongs to this registry.
    pub fn handles(method: &str) -> bool {
        HOST_METHODS.contains(&method)
    }

    pub fn version(&self) -> u64 {
        self.version
    }

    pub fn hint_events(&self) -> u64 {
        self.hint_events
    }

    /// Takes a `$register...` or `$unregister` call from the host; other methods are ignored.
    pub fn apply_host_call(&mut self, method: &str, args: &[Arg]) {
        if !Self::handles(method) {
            return;
        }
        self.version += 1;
        let json = |index: usize| match args.get(index) {
            Some(Arg::Json(value)) => value.clone(),
            _ => Value::Null,
        };
        if method.starts_with("$emit") {
            self.hint_events += 1;
            return;
        }
        let Some(handle) = json(0).as_u64() else { return };
        let provider = match method {
            // `$registerCompletionsProvider(handle, selector, triggerCharacters, supportsResolve, extensionId)`
            "$registerCompletionsProvider" => Some((ProviderKind::Completion, json(4))),
            "$registerHoverProvider" => Some((ProviderKind::Hover, Value::Null)),
            "$registerDefinitionSupport" => Some((ProviderKind::Definition, Value::Null)),
            // `$registerReferenceSupport(handle, selector)`, `$registerRenameSupport(handle, selector, supportsResolveLocation)`
            "$registerReferenceSupport" => Some((ProviderKind::References, Value::Null)),
            "$registerRenameSupport" => Some((ProviderKind::Rename, Value::Null)),
            // `$registerSignatureHelpProvider(handle, selector, metadata)`
            "$registerSignatureHelpProvider" => Some((ProviderKind::SignatureHelp, Value::Null)),
            // `$registerCodeActionSupport(handle, selector, metadata, displayName, extensionId, supportsResolve)`
            // (`$registerQuickFixSupport` in older hosts).
            "$registerCodeActionSupport" | "$registerQuickFixSupport" => Some((ProviderKind::CodeActions, json(4))),
            // `$registerInlineCompletionsSupport(handle, selector, supportsHandleEvents, extensionId, extensionVersion, ...)`
            "$registerInlineCompletionsSupport" => Some((ProviderKind::InlineCompletion, json(3))),
            // `$registerCodeLensSupport(handle, selector, eventHandle)`, `$registerInlayHintsProvider(handle, selector,
            // supportsResolve, eventHandle, displayName)`, `$registerDocumentSymbolProvider(handle, selector, displayName)`,
            // `$registerDocumentHighlightProvider(handle, selector)`.
            "$registerCodeLensSupport" => Some((ProviderKind::CodeLens, Value::Null)),
            "$registerInlayHintsProvider" => Some((ProviderKind::InlayHints, Value::Null)),
            "$registerDocumentSymbolProvider" => Some((ProviderKind::DocumentSymbols, Value::Null)),
            "$registerDocumentHighlightProvider" => Some((ProviderKind::DocumentHighlights, Value::Null)),
            // `$registerDocumentLinkProvider(handle, selector, supportsResolve)`
            "$registerDocumentLinkProvider" => Some((ProviderKind::DocumentLinks, Value::Null)),
            _ => None,
        };
        if let Some((kind, extension_id)) = provider {
            let trigger_characters = if kind == ProviderKind::Completion { json(2).as_array().into_iter().flatten().filter_map(Value::as_str).map(str::to_owned).collect() } else { Vec::new() };
            self.providers.push(LanguageProvider {
                handle,
                kind,
                selector: parse_selector(&json(1)),
                trigger_characters,
                extension_id: extension_id["value"].as_str().or(extension_id.as_str()).unwrap_or_default().to_owned(),
            });
            return;
        }
        let kind = match method {
            "$registerDocumentFormattingSupport" => FormatterKind::Document,
            "$registerRangeFormattingSupport" => FormatterKind::Range,
            "$unregister" => {
                self.formatters.retain(|formatter| formatter.handle != handle);
                self.providers.retain(|provider| provider.handle != handle);
                return;
            }
            _ => return,
        };
        let extension_id = json(2);
        self.formatters.push(Formatter {
            handle,
            kind,
            selector: parse_selector(&json(1)),
            extension_id: extension_id["value"].as_str().or(extension_id.as_str()).unwrap_or_default().to_owned(),
            display_name: json(3).as_str().map(str::to_owned),
            supports_ranges: kind == FormatterKind::Range && json(4) == Value::Bool(true),
        });
    }

    pub fn clear(&mut self) {
        self.version += 1;
        self.formatters.clear();
        self.providers.clear();
    }

    /// The providers of `kind` that select the document, newest registration first.
    pub fn providers_for(&self, kind: ProviderKind, language: &str, scheme: &str, path: &str) -> Vec<LanguageProvider> {
        let mut found: Vec<LanguageProvider> = self.providers.iter().filter(|provider| provider.kind == kind && provider.selector.iter().any(|filter| filter.matches(language, scheme, path))).cloned().collect();
        found.reverse();
        found
    }

    pub fn has_any_providers(&self) -> bool {
        !self.providers.is_empty()
    }

    /// Whether any completion, hover or definition provider selects the document.
    pub fn has_providers_for(&self, language: &str, scheme: &str, path: &str) -> bool {
        self.providers.iter().any(|provider| provider.selector.iter().any(|filter| filter.matches(language, scheme, path)))
    }

    pub fn get(&self, handle: u64) -> Option<&Formatter> {
        self.formatters.iter().find(|formatter| formatter.handle == handle)
    }

    /// The formatters of `kind` that select the document, newest registration first.
    pub fn formatters_for(&self, kind: FormatterKind, language: &str, scheme: &str, path: &str) -> Vec<Formatter> {
        let mut found: Vec<Formatter> = self.formatters.iter().filter(|formatter| formatter.kind == kind && formatter.selector_matches(language, scheme, path)).cloned().collect();
        found.reverse();
        found
    }
}

/// The selector is an array of filters, a lone filter, or language ids as plain strings.
fn parse_selector(value: &Value) -> Vec<DocumentFilter> {
    match value {
        Value::Array(items) => items.iter().map(parse_filter).collect(),
        other => vec![parse_filter(other)],
    }
}

fn parse_filter(value: &Value) -> DocumentFilter {
    if let Some(language) = value.as_str() {
        return DocumentFilter { language: Some(language.to_owned()), ..DocumentFilter::default() };
    }
    let text = |key: &str| value[key].as_str().map(str::to_owned);
    // A pattern is a glob string or a relative pattern `{ baseUri, pattern }`.
    let pattern = text("pattern").or_else(|| value["pattern"]["pattern"].as_str().map(str::to_owned));
    DocumentFilter { language: text("language"), scheme: text("scheme"), pattern }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn call(registry: &mut FormatterRegistry, method: &str, args: Vec<Value>) {
        let args: Vec<Arg> = args.into_iter().map(Arg::Json).collect();
        registry.apply_host_call(method, &args);
    }

    fn register_prettier(registry: &mut FormatterRegistry) {
        let selector = json!([{ "$serialized": true, "language": "javascript", "scheme": "file" }, { "pattern": "**/*.{ts,tsx}" }]);
        call(registry, "$registerDocumentFormattingSupport", vec![json!(3), selector, json!({ "value": "esbenp.prettier-vscode" }), json!("Prettier")]);
    }

    #[test]
    fn stores_the_registration_fields() {
        let mut registry = FormatterRegistry::default();
        register_prettier(&mut registry);
        let formatter = registry.get(3).unwrap();
        assert_eq!(formatter.extension_id, "esbenp.prettier-vscode");
        assert_eq!(formatter.display_name.as_deref(), Some("Prettier"));
        assert_eq!(formatter.kind, FormatterKind::Document);
    }

    #[test]
    fn selector_matches_language_scheme_and_glob() {
        let mut registry = FormatterRegistry::default();
        register_prettier(&mut registry);
        let formatter = registry.get(3).unwrap();
        assert!(formatter.selector_matches("javascript", "file", "/p/a.js"));
        assert!(!formatter.selector_matches("javascript", "untitled", "/p/a.js"));
        assert!(formatter.selector_matches("plaintext", "file", "/p/deep/a.tsx"));
        assert!(!formatter.selector_matches("css", "file", "/p/a.css"));
    }

    #[test]
    fn unregister_removes_and_newest_comes_first() {
        let mut registry = FormatterRegistry::default();
        register_prettier(&mut registry);
        call(&mut registry, "$registerDocumentFormattingSupport", vec![json!(4), json!(["javascript"]), json!({ "value": "other.fmt" }), Value::Null]);
        let found = registry.formatters_for(FormatterKind::Document, "javascript", "file", "/p/a.js");
        assert_eq!(found.iter().map(|formatter| formatter.handle).collect::<Vec<_>>(), [4, 3]);
        call(&mut registry, "$unregister", vec![json!(4)]);
        assert!(registry.get(4).is_none());
        assert!(registry.formatters_for(FormatterKind::Range, "javascript", "file", "/p/a.js").is_empty());
    }

    #[test]
    fn range_registration_reads_supports_ranges() {
        let mut registry = FormatterRegistry::default();
        call(&mut registry, "$registerRangeFormattingSupport", vec![json!(5), json!(["css"]), json!({ "value": "x.y" }), json!("Y"), json!(true)]);
        assert!(registry.get(5).unwrap().supports_ranges);
    }

    #[test]
    fn language_providers_are_kept_by_kind() {
        let mut registry = FormatterRegistry::default();
        call(&mut registry, "$registerCompletionsProvider", vec![json!(9), json!([{ "language": "php" }]), json!(["$", ">"]), json!(true), json!({ "value": "bmewburn.vscode-intelephense-client" })]);
        call(&mut registry, "$registerHoverProvider", vec![json!(10), json!([{ "language": "php" }])]);
        let completion = registry.providers_for(ProviderKind::Completion, "php", "file", "/a.php");
        assert_eq!(completion.len(), 1);
        assert_eq!(completion[0].trigger_characters, ["$", ">"]);
        assert_eq!(completion[0].extension_id, "bmewburn.vscode-intelephense-client");
        assert!(registry.has_providers_for("php", "file", "/a.php"));
        call(&mut registry, "$unregister", vec![json!(10)]);
        assert!(registry.providers_for(ProviderKind::Hover, "php", "file", "/a.php").is_empty());
        call(&mut registry, "$registerReferenceSupport", vec![json!(11), json!([{ "language": "php" }])]);
        call(&mut registry, "$registerRenameSupport", vec![json!(12), json!([{ "language": "php" }]), json!(true)]);
        assert_eq!(registry.providers_for(ProviderKind::References, "php", "file", "/a.php")[0].handle, 11);
        assert_eq!(registry.providers_for(ProviderKind::Rename, "php", "file", "/a.php")[0].handle, 12);
        call(&mut registry, "$registerSignatureHelpProvider", vec![json!(13), json!([{ "language": "php" }]), json!({ "triggerCharacters": ["("] })]);
        call(&mut registry, "$registerQuickFixSupport", vec![json!(14), json!([{ "language": "php" }]), json!({}), json!("ESLint"), json!("dbaeumer.vscode-eslint"), json!(false)]);
        assert_eq!(registry.providers_for(ProviderKind::SignatureHelp, "php", "file", "/a.php")[0].handle, 13);
        assert_eq!(registry.providers_for(ProviderKind::CodeActions, "php", "file", "/a.php")[0].extension_id, "dbaeumer.vscode-eslint");
        call(&mut registry, "$registerInlineCompletionsSupport", vec![json!(15), json!([{ "scheme": "file" }]), json!(false), json!("codeium.codeium"), json!("1.0.0")]);
        let inline = registry.providers_for(ProviderKind::InlineCompletion, "rust", "file", "/a.rs");
        assert_eq!((inline[0].handle, inline[0].extension_id.as_str()), (15, "codeium.codeium"));
        call(&mut registry, "$registerCodeLensSupport", vec![json!(16), json!([{ "language": "php" }]), json!(17)]);
        assert_eq!(registry.providers_for(ProviderKind::CodeLens, "php", "file", "/a.php")[0].handle, 16);
        call(&mut registry, "$emitCodeLensEvent", vec![json!(17)]);
        assert_eq!(registry.hint_events(), 1);
        assert_eq!(registry.providers_for(ProviderKind::CodeLens, "php", "file", "/a.php").len(), 1);
    }

    #[test]
    fn every_handled_method_changes_the_registry() {
        for method in HOST_METHODS.iter().filter(|method| **method != "$unregister" && !method.starts_with("$emit")) {
            let mut registry = FormatterRegistry::default();
            call(&mut registry, method, vec![json!(1), json!(["php"]), json!({}), json!("Name"), json!("a.b")]);
            assert!(registry.has_any_providers() || registry.get(1).is_some(), "{method} stored nothing");
            call(&mut registry, "$unregister", vec![json!(1)]);
            assert!(!registry.has_any_providers() && registry.get(1).is_none());
        }
        assert!(!FormatterRegistry::handles("$setLanguageConfiguration"));
    }

    #[test]
    fn an_empty_filter_matches_nothing() {
        assert!(!DocumentFilter::default().matches("a", "file", "/a"));
    }
}
