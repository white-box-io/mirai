//! The formatters extensions register through MainThreadLanguageFeatures (extHost.protocol.ts):
//! `$registerDocumentFormattingSupport(handle, selector, extensionId, displayName)`,
//! `$registerRangeFormattingSupport(handle, selector, extensionId, displayName, supportsRanges)`, `$unregister(handle)`.

use std::sync::{Arc, Mutex};

use serde_json::Value;

use super::glob::glob_matches;
use crate::rpc::Arg;

pub type SharedRegistry = Arc<Mutex<FormatterRegistry>>;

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

#[derive(Default)]
pub struct FormatterRegistry {
    formatters: Vec<Formatter>,
}

impl FormatterRegistry {
    /// Takes a `$register...` or `$unregister` call from the host; other methods are ignored.
    pub fn apply_host_call(&mut self, method: &str, args: &[Arg]) {
        let json = |index: usize| match args.get(index) {
            Some(Arg::Json(value)) => value.clone(),
            _ => Value::Null,
        };
        let Some(handle) = json(0).as_u64() else { return };
        let kind = match method {
            "$registerDocumentFormattingSupport" => FormatterKind::Document,
            "$registerRangeFormattingSupport" => FormatterKind::Range,
            "$unregister" => {
                self.formatters.retain(|formatter| formatter.handle != handle);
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
        self.formatters.clear();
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
    fn an_empty_filter_matches_nothing() {
        assert!(!DocumentFilter::default().matches("a", "file", "/a"));
    }
}
