//! Symbols from a tree-sitter parse: the fallback for Ctrl+Shift+O when no language server lists them.
//! Each pattern is a tree-sitter query; `@def.<kind>` marks the whole item and `@name` its name.

use crate::symbols::Symbol;
use gpui_component::highlighter::LanguageRegistry;
use std::path::Path;
use tree_sitter::{Language, Node, Parser, Query, QueryCursor, StreamingIterator as _};

const MAX_DEPTH: u8 = 4;
const CONTAINER_KINDS: [&str; 4] = ["class", "impl", "interface", "struct"];

const RUST: &[&str] = &[
    "(function_item name: (identifier) @name) @def.function",
    "(struct_item name: (type_identifier) @name) @def.struct",
    "(enum_item name: (type_identifier) @name) @def.enum",
    "(trait_item name: (type_identifier) @name) @def.interface",
    "(mod_item name: (identifier) @name) @def.module",
    "(impl_item type: (_) @name) @def.impl",
];
const JAVASCRIPT: &[&str] = &[
    "(function_declaration name: (identifier) @name) @def.function",
    "(class_declaration name: (identifier) @name) @def.class",
    "(method_definition name: (property_identifier) @name) @def.method",
    "(variable_declarator name: (identifier) @name value: (arrow_function)) @def.function",
];
const TYPESCRIPT: &[&str] = &[
    "(function_declaration name: (identifier) @name) @def.function",
    "(class_declaration name: (type_identifier) @name) @def.class",
    "(method_definition name: (property_identifier) @name) @def.method",
    "(interface_declaration name: (type_identifier) @name) @def.interface",
    "(enum_declaration name: (identifier) @name) @def.enum",
    "(variable_declarator name: (identifier) @name value: (arrow_function)) @def.function",
];
const PYTHON: &[&str] = &["(function_definition name: (identifier) @name) @def.function", "(class_definition name: (identifier) @name) @def.class"];
const PHP: &[&str] = &[
    "(function_definition name: (name) @name) @def.function",
    "(class_declaration name: (name) @name) @def.class",
    "(method_declaration name: (name) @name) @def.method",
    "(interface_declaration name: (name) @name) @def.interface",
    "(trait_declaration name: (name) @name) @def.interface",
    "(enum_declaration name: (name) @name) @def.enum",
];
const GO: &[&str] = &[
    "(function_declaration name: (identifier) @name) @def.function",
    "(method_declaration name: (field_identifier) @name) @def.method",
    "(type_spec name: (type_identifier) @name) @def.type",
];
const JAVA: &[&str] = &[
    "(class_declaration name: (identifier) @name) @def.class",
    "(interface_declaration name: (identifier) @name) @def.interface",
    "(enum_declaration name: (identifier) @name) @def.enum",
    "(method_declaration name: (identifier) @name) @def.method",
];
const MARKDOWN: &[&str] = &["(atx_heading) @def.heading", "(setext_heading) @def.heading"];

fn patterns_for(language_name: &str) -> Option<&'static [&'static str]> {
    Some(match language_name {
        "rust" => RUST,
        "javascript" => JAVASCRIPT,
        "typescript" | "tsx" => TYPESCRIPT,
        "python" => PYTHON,
        "php" => PHP,
        "go" => GO,
        "java" => JAVA,
        "markdown" => MARKDOWN,
        _ => return None,
    })
}

struct Definition {
    start: usize,
    end: usize,
    name: String,
    kind: &'static str,
    line: u32,
}

/// None = no grammar or no usable query for this file, so the caller falls back to the line scan.
pub fn list(path: &Path, text: &str) -> Option<Vec<Symbol>> {
    let language_name = crate::language::name_for(path);
    let patterns = patterns_for(language_name)?;
    let language = LanguageRegistry::singleton().language(language_name)?.language?;
    let mut symbols = list_with(&language, language_name, patterns, text)?;
    if language_name == "markdown" {
        let levels = markdown_levels(&language, text);
        if levels.len() == symbols.len() {
            symbols.iter_mut().zip(levels).for_each(|(symbol, level)| symbol.depth = (level - 1).min(MAX_DEPTH));
        }
    }
    Some(symbols)
}

fn list_with(language: &Language, language_name: &str, patterns: &[&str], text: &str) -> Option<Vec<Symbol>> {
    let mut parser = Parser::new();
    parser.set_language(language).ok()?;
    let tree = parser.parse(text, None)?;
    let mut definitions = Vec::new();
    let mut any_pattern_compiled = false;
    for pattern in patterns {
        let Ok(query) = Query::new(language, pattern) else { continue };
        any_pattern_compiled = true;
        collect_definitions(&query, tree.root_node(), text, &mut definitions);
    }
    any_pattern_compiled.then(|| into_symbols(definitions, language_name == "markdown"))
}

fn collect_definitions(query: &Query, root: Node, text: &str, definitions: &mut Vec<Definition>) {
    let names = query.capture_names();
    let mut cursor = QueryCursor::new();
    let mut matches = cursor.matches(query, root, text.as_bytes());
    while let Some(found) = matches.next() {
        let mut name_node = None;
        let mut definition_node = None;
        for capture in found.captures {
            let capture_name = names[capture.index as usize];
            if capture_name == "name" {
                name_node = Some(capture.node);
            } else if let Some(kind) = capture_name.strip_prefix("def.") {
                definition_node = Some((capture.node, kind_label(kind)));
            }
        }
        let Some((node, kind)) = definition_node else { continue };
        let name = match name_node {
            Some(name_node) => text.get(name_node.byte_range()).unwrap_or("").to_string(),
            None => heading_title(node, text),
        };
        if name.is_empty() {
            continue;
        }
        definitions.push(Definition { start: node.start_byte(), end: node.end_byte(), name, kind, line: node.start_position().row as u32 + 1 });
    }
}

fn kind_label(kind: &str) -> &'static str {
    match kind {
        "function" => "function",
        "method" => "method",
        "class" => "class",
        "struct" => "struct",
        "enum" => "enum",
        "interface" => "interface",
        "module" => "module",
        "impl" => "impl",
        "type" => "type",
        _ => "heading",
    }
}

fn heading_title(heading: Node, text: &str) -> String {
    let content = heading.child_by_field_name("heading_content").or_else(|| heading.named_child(1));
    let raw = content.and_then(|node| text.get(node.byte_range())).unwrap_or("");
    raw.trim().to_string()
}

fn heading_level(heading: Node) -> u8 {
    let mut cursor = heading.walk();
    let marker = heading.children(&mut cursor).find(|child| child.kind().ends_with("_marker") || child.kind().starts_with("setext_h"));
    let digit = marker.and_then(|node| node.kind().chars().find(|character| character.is_ascii_digit()));
    digit.and_then(|digit| digit.to_digit(10)).unwrap_or(1) as u8
}

fn into_symbols(mut definitions: Vec<Definition>, markdown: bool) -> Vec<Symbol> {
    definitions.sort_by_key(|definition| (definition.start, std::cmp::Reverse(definition.end)));
    definitions.dedup_by(|later, earlier| later.start == earlier.start && later.name == earlier.name);
    let mut symbols = Vec::new();
    let mut open: Vec<(usize, &'static str)> = Vec::new();
    for definition in &definitions {
        open.retain(|(end, _)| *end > definition.start);
        let kind = method_inside_container(definition.kind, &open);
        let depth = if markdown { 0 } else { open.len() as u8 };
        symbols.push(Symbol { name: definition.name.clone(), kind, line: definition.line, depth: depth.min(MAX_DEPTH) });
        open.push((definition.end, definition.kind));
    }
    symbols
}

fn method_inside_container(kind: &'static str, open: &[(usize, &'static str)]) -> &'static str {
    let in_container = open.last().is_some_and(|(_, parent)| CONTAINER_KINDS.contains(parent));
    if kind == "function" && in_container { "method" } else { kind }
}

/// Markdown levels need the heading node itself, so they are read in a second pass over the same parse.
pub fn markdown_levels(language: &Language, text: &str) -> Vec<u8> {
    let mut parser = Parser::new();
    if parser.set_language(language).is_err() {
        return Vec::new();
    }
    let Some(tree) = parser.parse(text, None) else { return Vec::new() };
    let Ok(query) = Query::new(language, "(atx_heading) @heading") else { return Vec::new() };
    let mut cursor = QueryCursor::new();
    let mut matches = cursor.matches(&query, tree.root_node(), text.as_bytes());
    let mut levels = Vec::new();
    while let Some(found) = matches.next() {
        levels.extend(found.captures.iter().map(|capture| heading_level(capture.node)));
    }
    levels
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(symbols: &[Symbol]) -> Vec<(String, &'static str, u32, u8)> {
        symbols.iter().map(|symbol| (symbol.name.clone(), symbol.kind, symbol.line, symbol.depth)).collect()
    }

    fn listed(file: &str, text: &str) -> Vec<(String, &'static str, u32, u8)> {
        names(&list(Path::new(file), text).expect("grammar available"))
    }

    #[::core::prelude::v1::test]
    fn rust_items_methods_and_comments() {
        let text = "pub struct Foo {}\nimpl Foo {\n    pub fn run(&self) {}\n}\n// fn nope() {}\nfn top() {}\n";
        assert_eq!(
            listed("a.rs", text),
            vec![("Foo".into(), "struct", 1, 0), ("Foo".into(), "impl", 2, 0), ("run".into(), "method", 3, 1), ("top".into(), "function", 6, 0)]
        );
    }

    #[::core::prelude::v1::test]
    fn python_class_and_method() {
        let text = "class A:\n    def go(self):\n        pass\n\ndef free():\n    pass\n";
        assert_eq!(listed("a.py", text), vec![("A".into(), "class", 1, 0), ("go".into(), "method", 2, 1), ("free".into(), "function", 5, 0)]);
    }

    #[::core::prelude::v1::test]
    fn javascript_functions_classes_and_arrows() {
        let text = "function a() {}\nclass B { m() {} }\nconst c = () => 1;\n";
        let found = listed("a.js", text);
        let kinds: Vec<_> = found.iter().map(|(name, kind, ..)| (name.as_str(), *kind)).collect();
        assert_eq!(kinds, vec![("a", "function"), ("B", "class"), ("m", "method"), ("c", "function")]);
    }

    #[::core::prelude::v1::test]
    fn php_class_method_function() {
        let text = "<?php\nclass A {\n  public function m() {}\n}\nfunction f() {}\n";
        let found = listed("a.php", text);
        let kinds: Vec<_> = found.iter().map(|(name, kind, ..)| (name.as_str(), *kind)).collect();
        assert_eq!(kinds, vec![("A", "class"), ("m", "method"), ("f", "function")]);
    }

    #[::core::prelude::v1::test]
    fn markdown_headings_with_levels() {
        let text = "# Title\n\ntext\n\n## Part\n";
        let language = LanguageRegistry::singleton().language("markdown").and_then(|config| config.language).expect("markdown grammar");
        let found = list(Path::new("a.md"), text).expect("grammar available");
        assert_eq!(found.iter().map(|symbol| (symbol.name.as_str(), symbol.line)).collect::<Vec<_>>(), vec![("Title", 1), ("Part", 5)]);
        assert_eq!(markdown_levels(&language, text), vec![1, 2]);
        assert_eq!(found.iter().map(|symbol| symbol.depth).collect::<Vec<_>>(), vec![0, 1]);
    }

    #[::core::prelude::v1::test]
    fn unknown_language_has_no_tree_symbols() {
        assert!(list(Path::new("a.txt"), "fn x() {}").is_none());
    }
}
