//! Extension host answers as LSP types for the editor: completion lists (`ISuggestResultDto`), hovers, definition
//! links and problems. Pure functions, unit tested.

use lsp_types::{
    CompletionItem, CompletionItemKind, CompletionTextEdit, Diagnostic, DiagnosticSeverity, Documentation, Hover, HoverContents, InsertTextFormat, LocationLink, MarkupContent, MarkupKind,
    NumberOrString, Position, Range, TextEdit,
};
use serde_json::Value;
use vscode_exthost::features::diagnostics::HostDiagnostic;

/// A 1-based `IRange` as a zero-based LSP range.
fn range(value: &Value) -> Option<Range> {
    let number = |key: &str| value[key].as_u64().map(|number| number.saturating_sub(1) as u32);
    Some(Range::new(Position::new(number("startLineNumber")?, number("startColumn")?), Position::new(number("endLineNumber")?, number("endColumn")?)))
}

/// Monaco's `CompletionItemKind` numbers as LSP kinds.
fn kind(monaco: u64) -> CompletionItemKind {
    match monaco {
        0 => CompletionItemKind::METHOD,
        1 => CompletionItemKind::FUNCTION,
        2 => CompletionItemKind::CONSTRUCTOR,
        3 => CompletionItemKind::FIELD,
        4 => CompletionItemKind::VARIABLE,
        5 => CompletionItemKind::CLASS,
        6 => CompletionItemKind::STRUCT,
        7 => CompletionItemKind::INTERFACE,
        8 => CompletionItemKind::MODULE,
        9 => CompletionItemKind::PROPERTY,
        10 => CompletionItemKind::EVENT,
        11 => CompletionItemKind::OPERATOR,
        12 => CompletionItemKind::UNIT,
        13 => CompletionItemKind::VALUE,
        14 => CompletionItemKind::CONSTANT,
        15 => CompletionItemKind::ENUM,
        16 => CompletionItemKind::ENUM_MEMBER,
        17 => CompletionItemKind::KEYWORD,
        19 => CompletionItemKind::COLOR,
        20 => CompletionItemKind::FILE,
        21 => CompletionItemKind::REFERENCE,
        23 => CompletionItemKind::FOLDER,
        24 => CompletionItemKind::TYPE_PARAMETER,
        27 => CompletionItemKind::SNIPPET,
        _ => CompletionItemKind::TEXT,
    }
}

fn markdown_text(value: &Value) -> Option<String> {
    match value {
        Value::String(text) => Some(text.clone()),
        Value::Object(object) => object.get("value").and_then(Value::as_str).map(str::to_owned),
        _ => None,
    }
}

/// `{ a: defaultRanges { insert, replace }, b: items, c: incomplete }` as completion items. Each item replaces its
/// own range, else the default insert range (VS Code's default `editor.suggest.insertMode`).
pub(crate) fn completion_items(answer: &Value) -> Vec<CompletionItem> {
    let default_range = range(&answer["a"]["insert"]);
    answer["b"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|item| {
            let label = match &item["a"] {
                Value::String(label) => label.clone(),
                Value::Object(object) => object.get("label").and_then(Value::as_str)?.to_owned(),
                _ => return None,
            };
            let insert_text = item["h"].as_str().map(str::to_owned).unwrap_or_else(|| label.clone());
            let snippet = item["i"].as_u64().is_some_and(|rules| rules & 4 != 0);
            let item_range = range(&item["j"]).or_else(|| range(&item["j"]["insert"])).or(default_range);
            Some(CompletionItem {
                kind: Some(item["b"].as_u64().map(kind).unwrap_or(CompletionItemKind::TEXT)),
                detail: item["c"].as_str().map(str::to_owned).or_else(|| item["a"]["description"].as_str().map(str::to_owned)),
                documentation: markdown_text(&item["d"]).filter(|text| !text.is_empty()).map(|value| Documentation::MarkupContent(MarkupContent { kind: MarkupKind::Markdown, value })),
                sort_text: item["e"].as_str().map(str::to_owned),
                filter_text: item["f"].as_str().map(str::to_owned),
                preselect: item["g"].as_bool(),
                insert_text_format: Some(if snippet { InsertTextFormat::SNIPPET } else { InsertTextFormat::PLAIN_TEXT }),
                text_edit: item_range.map(|range| CompletionTextEdit::Edit(TextEdit { range, new_text: insert_text.clone() })),
                insert_text: Some(insert_text),
                label,
                ..CompletionItem::default()
            })
        })
        .collect()
}

/// `{ contents: [IMarkdownString], range }` as one hover.
pub(crate) fn hover(answer: &Value) -> Option<Hover> {
    let parts: Vec<String> = answer["contents"].as_array()?.iter().filter_map(markdown_text).filter(|text| !text.trim().is_empty()).collect();
    if parts.is_empty() {
        return None;
    }
    Some(Hover { contents: HoverContents::Markup(MarkupContent { kind: MarkupKind::Markdown, value: parts.join("\n\n---\n\n") }), range: range(&answer["range"]) })
}

/// `[{ uri, range, targetSelectionRange?, originSelectionRange? }]` as LSP links (files only).
pub(crate) fn definition_links(answer: &Value) -> Vec<LocationLink> {
    let links: Vec<&Value> = match answer {
        Value::Array(items) => items.iter().collect(),
        Value::Object(_) => vec![answer],
        _ => Vec::new(),
    };
    links
        .into_iter()
        .filter_map(|link| {
            if link["uri"]["scheme"].as_str().is_some_and(|scheme| scheme != "file") {
                return None;
            }
            let path = link["uri"]["path"].as_str()?;
            let target_uri = format!("file://{}", if path.starts_with('/') { path.to_owned() } else { format!("/{path}") }).parse().ok()?;
            let target_range = range(&link["range"])?;
            Some(LocationLink { origin_selection_range: range(&link["originSelectionRange"]), target_uri, target_range, target_selection_range: range(&link["targetSelectionRange"]).unwrap_or(target_range) })
        })
        .collect()
}

pub(crate) fn diagnostic(problem: &HostDiagnostic) -> Diagnostic {
    let severity = match problem.severity {
        1 => DiagnosticSeverity::ERROR,
        2 => DiagnosticSeverity::WARNING,
        3 => DiagnosticSeverity::INFORMATION,
        _ => DiagnosticSeverity::HINT,
    };
    Diagnostic {
        range: Range::new(Position::new(problem.start_line, problem.start_character), Position::new(problem.end_line, problem.end_character)),
        severity: Some(severity),
        code: problem.code.clone().map(NumberOrString::String),
        source: problem.source.clone(),
        message: problem.message.clone(),
        ..Diagnostic::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn one_based(line: u64, start: u64, end: u64) -> Value {
        json!({ "startLineNumber": line, "startColumn": start, "endLineNumber": line, "endColumn": end })
    }

    #[::core::prelude::v1::test]
    fn completion_items_take_the_default_range_and_snippet_rule() {
        let answer = json!({
            "a": { "insert": one_based(1, 7, 9), "replace": one_based(1, 7, 12) },
            "b": [
                { "a": "$foo", "b": 4, "c": "string" },
                { "a": { "label": "for", "description": "loop" }, "b": 27, "h": "for (${1}) {}", "i": 4, "j": one_based(1, 1, 9) }
            ]
        });
        let items = completion_items(&answer);
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].kind, Some(CompletionItemKind::VARIABLE));
        let Some(CompletionTextEdit::Edit(edit)) = &items[0].text_edit else { panic!("no edit") };
        assert_eq!(edit.range, Range::new(Position::new(0, 6), Position::new(0, 8)));
        assert_eq!(items[1].insert_text_format, Some(InsertTextFormat::SNIPPET));
        assert_eq!(items[1].detail.as_deref(), Some("loop"));
    }

    #[::core::prelude::v1::test]
    fn hover_and_definition_read_the_host_shapes() {
        let hover = hover(&json!({ "contents": [{ "value": "**foo**" }, { "value": "" }], "range": one_based(2, 1, 4), "id": 0 })).unwrap();
        assert_eq!(hover.range, Some(Range::new(Position::new(1, 0), Position::new(1, 3))));
        let links = definition_links(&json!([{ "uri": { "scheme": "file", "path": "/c:/p/a.php" }, "range": one_based(3, 1, 5) }]));
        assert_eq!(links.len(), 1);
        assert_eq!(links[0].target_uri.as_str(), "file:///c:/p/a.php");
        assert!(definition_links(&json!([{ "uri": { "scheme": "untitled", "path": "x" }, "range": one_based(1, 1, 1) }])).is_empty());
    }
}
