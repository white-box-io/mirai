//! Symbol extraction per language with tree-sitter (functions, classes, methods, consts, top-level CSS selectors).

use serde::{Deserialize, Serialize};
use std::cmp::Reverse;
use std::path::Path;
use std::sync::OnceLock;
use streaming_iterator::StreamingIterator;
use tree_sitter::{Node, Parser, Query, QueryCursor};

const MAX_ARGS_CHARS: usize = 60;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SymbolKind {
    Function,
    Method,
    Class,
    Const,
    Selector,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Symbol {
    pub kind: SymbolKind,
    pub name: String,
    pub args: String,
    /// Line of the name (1-based).
    pub line: usize,
    /// Last line of the whole definition (1-based).
    #[serde(default)]
    pub end_line: usize,
}

impl Symbol {
    /// One outline line, for example `fn save(path, text) :12`.
    pub fn render(&self) -> String {
        match self.kind {
            SymbolKind::Function => format!("fn {}({}) :{}", self.name, self.args, self.line),
            SymbolKind::Method => format!("method {}({}) :{}", self.name, self.args, self.line),
            SymbolKind::Class => format!("class {} :{}", self.name, self.line),
            SymbolKind::Const => format!("const {} :{}", self.name, self.line),
            SymbolKind::Selector => format!("{} :{}", self.name, self.line),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Language {
    Php,
    Script,
    Rust,
    Python,
    Css,
}

impl Language {
    pub fn from_path(path: &Path) -> Option<Language> {
        let extension = path.extension()?.to_str()?.to_ascii_lowercase();
        match extension.as_str() {
            "php" => Some(Language::Php),
            "js" | "jsx" | "mjs" | "cjs" | "ts" | "tsx" => Some(Language::Script),
            "rs" => Some(Language::Rust),
            "py" => Some(Language::Python),
            "css" | "scss" => Some(Language::Css),
            _ => None,
        }
    }
}

struct Grammar {
    language: tree_sitter::Language,
    query: Query,
    /// A definition inside one of these node kinds is a local helper and is skipped.
    local_scopes: &'static [&'static str],
    refine_kind: fn(SymbolKind, Node) -> SymbolKind,
}

fn keep_kind(kind: SymbolKind, _definition: Node) -> SymbolKind {
    kind
}

fn python_method_kind(kind: SymbolKind, definition: Node) -> SymbolKind {
    if kind != SymbolKind::Function {
        return kind;
    }
    let mut parent = definition.parent();
    if parent.is_some_and(|node| node.kind() == "decorated_definition") {
        parent = parent.and_then(|node| node.parent());
    }
    let body_of_class = parent
        .filter(|node| node.kind() == "block")
        .and_then(|node| node.parent())
        .is_some_and(|node| node.kind() == "class_definition");
    if body_of_class { SymbolKind::Method } else { kind }
}

fn build_grammar(
    language: tree_sitter::Language,
    query_source: &str,
    local_scopes: &'static [&'static str],
    refine_kind: fn(SymbolKind, Node) -> SymbolKind,
) -> Grammar {
    let query = Query::new(&language, query_source).expect("symbol query is valid");
    Grammar { language, query, local_scopes, refine_kind }
}

fn grammar_for(language: Language) -> &'static Grammar {
    static PHP: OnceLock<Grammar> = OnceLock::new();
    static SCRIPT: OnceLock<Grammar> = OnceLock::new();
    static RUST: OnceLock<Grammar> = OnceLock::new();
    static PYTHON: OnceLock<Grammar> = OnceLock::new();
    static CSS: OnceLock<Grammar> = OnceLock::new();
    match language {
        Language::Php => PHP.get_or_init(|| {
            build_grammar(
                tree_sitter_php::LANGUAGE_PHP.into(),
                include_str!("queries/php.scm"),
                &["function_definition", "method_declaration", "anonymous_function", "arrow_function"],
                keep_kind,
            )
        }),
        Language::Script => SCRIPT.get_or_init(|| {
            build_grammar(
                tree_sitter_typescript::LANGUAGE_TSX.into(),
                include_str!("queries/script.scm"),
                &["function_declaration", "generator_function_declaration", "function_expression", "arrow_function", "method_definition"],
                keep_kind,
            )
        }),
        Language::Rust => RUST.get_or_init(|| {
            build_grammar(tree_sitter_rust::LANGUAGE.into(), include_str!("queries/rust.scm"), &["function_item"], keep_kind)
        }),
        Language::Python => PYTHON.get_or_init(|| {
            build_grammar(tree_sitter_python::LANGUAGE.into(), include_str!("queries/python.scm"), &["function_definition"], python_method_kind)
        }),
        Language::Css => CSS.get_or_init(|| build_grammar(tree_sitter_css::LANGUAGE.into(), include_str!("queries/css.scm"), &[], keep_kind)),
    }
}

struct Found {
    name_start_byte: usize,
    rank: u8,
    symbol: Symbol,
}

fn kind_from_capture(capture_name: &str) -> Option<SymbolKind> {
    match capture_name {
        "function" => Some(SymbolKind::Function),
        "method" => Some(SymbolKind::Method),
        "class" => Some(SymbolKind::Class),
        "const" => Some(SymbolKind::Const),
        "selector" => Some(SymbolKind::Selector),
        _ => None,
    }
}

/// When one name matches several kinds (a Rust method is also a function), the more specific kind wins.
fn kind_rank(kind: SymbolKind) -> u8 {
    match kind {
        SymbolKind::Method => 2,
        SymbolKind::Function => 1,
        _ => 0,
    }
}

fn collapse_whitespace(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn clean_args(raw_args: &str) -> String {
    let trimmed = raw_args.trim();
    let inner = trimmed.strip_prefix('(').and_then(|rest| rest.strip_suffix(')')).unwrap_or(trimmed);
    let joined = collapse_whitespace(inner);
    if joined.chars().count() <= MAX_ARGS_CHARS {
        return joined;
    }
    let shortened: String = joined.chars().take(MAX_ARGS_CHARS).collect();
    format!("{shortened}…")
}

fn is_local_definition(definition: Node, local_scopes: &[&str]) -> bool {
    let mut ancestor = definition.parent();
    while let Some(node) = ancestor {
        if local_scopes.contains(&node.kind()) {
            return true;
        }
        ancestor = node.parent();
    }
    false
}

fn last_line_of(definition: Node) -> usize {
    let end = definition.end_position();
    let start = definition.start_position();
    let ends_at_line_start = end.column == 0 && end.row > start.row;
    if ends_at_line_start { end.row } else { end.row + 1 }
}

fn node_text<'a>(node: Node, source: &'a str) -> &'a str {
    source.get(node.start_byte()..node.end_byte()).unwrap_or("")
}

fn found_from_match(grammar: &Grammar, captures: &[tree_sitter::QueryCapture], source: &str) -> Option<Found> {
    let capture_names = grammar.query.capture_names();
    let mut name_node = None;
    let mut args_node = None;
    let mut definition = None;
    for capture in captures {
        let capture_name = capture_names[capture.index as usize];
        match capture_name {
            "name" => name_node = Some(capture.node),
            "args" => args_node = Some(capture.node),
            other => {
                if let Some(kind) = kind_from_capture(other) {
                    definition = Some((kind, capture.node));
                }
            }
        }
    }
    let name_node = name_node.filter(|node| !node.is_missing())?;
    let (kind, definition) = definition?;
    if is_local_definition(definition, grammar.local_scopes) {
        return None;
    }
    let kind = (grammar.refine_kind)(kind, definition);
    let name = collapse_whitespace(node_text(name_node, source));
    if name.is_empty() {
        return None;
    }
    let args = args_node.map(|node| clean_args(node_text(node, source))).unwrap_or_default();
    let symbol = Symbol { kind, name, args, line: name_node.start_position().row + 1, end_line: last_line_of(definition) };
    Some(Found { name_start_byte: name_node.start_byte(), rank: kind_rank(kind), symbol })
}

pub fn extract(language: Language, text: &str) -> Vec<Symbol> {
    let grammar = grammar_for(language);
    let mut parser = Parser::new();
    if parser.set_language(&grammar.language).is_err() {
        return Vec::new();
    }
    let Some(tree) = parser.parse(text, None) else { return Vec::new() };
    let mut cursor = QueryCursor::new();
    let mut matches = cursor.matches(&grammar.query, tree.root_node(), text.as_bytes());
    let mut found_symbols = Vec::new();
    while let Some(query_match) = matches.next() {
        if let Some(found) = found_from_match(grammar, query_match.captures, text) {
            found_symbols.push(found);
        }
    }
    found_symbols.sort_by_key(|found| (found.name_start_byte, Reverse(found.rank)));
    found_symbols.dedup_by_key(|found| found.name_start_byte);
    found_symbols.into_iter().map(|found| found.symbol).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rendered(language: Language, text: &str) -> Vec<String> {
        extract(language, text).iter().map(Symbol::render).collect()
    }

    fn find(symbols: &[Symbol], name: &str) -> Symbol {
        symbols.iter().find(|symbol| symbol.name == name).unwrap_or_else(|| panic!("symbol {name} missing in {symbols:?}")).clone()
    }

    #[test]
    fn php_classes_methods_functions_and_consts() {
        let source = "<?php\nconst VERSION = 1;\nfunction helper($a, $b) {\n}\nfinal class Invoice {\n    const TAX = 18;\n    public static function create(array $data): self {\n    }\n}\n";
        assert_eq!(
            rendered(Language::Php, source),
            vec![
                "const VERSION :2",
                "fn helper($a, $b) :3",
                "class Invoice :5",
                "const TAX :6",
                "method create(array $data) :7",
            ]
        );
    }

    #[test]
    fn php_define_and_interface_trait_enum() {
        let source = "<?php\ndefine('APP_NAME', 'x');\ninterface Shape {}\ntrait Loud {}\nenum Suit {}\n";
        assert_eq!(rendered(Language::Php, source), vec!["const APP_NAME :2", "class Shape :3", "class Loud :4", "class Suit :5"]);
    }

    #[test]
    fn php_multi_line_function_signature() {
        let source = "<?php\nfunction build_report(\n    array $rows,\n    string $title = 'x',\n    ?int $limit = null\n): string {\n    return $title;\n}\n";
        let symbols = extract(Language::Php, source);
        let function = find(&symbols, "build_report");
        assert_eq!(function.kind, SymbolKind::Function);
        assert_eq!(function.args, "array $rows, string $title = 'x', ?int $limit = null");
        assert_eq!((function.line, function.end_line), (2, 8));
    }

    #[test]
    fn php_method_with_attributes() {
        let source = "<?php\nclass Api {\n    #[Route('/x', methods: ['GET'])]\n    #[Cache(\n        ttl: 60\n    )]\n    public function show(\n        int $id\n    ): void {\n        echo $id;\n    }\n}\n";
        let symbols = extract(Language::Php, source);
        let class = find(&symbols, "Api");
        assert_eq!((class.line, class.end_line), (2, 12));
        let method = find(&symbols, "show");
        assert_eq!(method.kind, SymbolKind::Method);
        assert_eq!(method.args, "int $id");
        assert_eq!((method.line, method.end_line), (7, 11));
    }

    #[test]
    fn javascript_functions_arrows_classes_and_methods() {
        let source = "export const MAX_ITEMS = 10;\nexport async function loadUser(id) {\n}\nconst add = (a, b) => a + b;\nclass Cart {\n  addItem(item) {\n    if (item) {\n    }\n  }\n}\n";
        assert_eq!(
            rendered(Language::Script, source),
            vec![
                "const MAX_ITEMS :1",
                "fn loadUser(id) :2",
                "fn add(a, b) :4",
                "class Cart :5",
                "method addItem(item) :6",
            ]
        );
    }

    #[test]
    fn javascript_arrow_const_spanning_lines() {
        let source = "export const fetchAll = async (\n  client,\n  options\n) => {\n  return client.get(options);\n};\nconst single = value =>\n  value + 1;\n";
        let symbols = extract(Language::Script, source);
        let fetch_all = find(&symbols, "fetchAll");
        assert_eq!(fetch_all.kind, SymbolKind::Function);
        assert_eq!(fetch_all.args, "client, options");
        assert_eq!((fetch_all.line, fetch_all.end_line), (1, 6));
        let single = find(&symbols, "single");
        assert_eq!(single.args, "value");
        assert_eq!((single.line, single.end_line), (7, 8));
    }

    #[test]
    fn typescript_interface_and_types() {
        let source = "export interface User {\n  id: number;\n  name: string;\n}\nexport type Id = string;\nenum Color {\n  Red,\n}\nabstract class Base {}\n";
        let symbols = extract(Language::Script, source);
        let user = find(&symbols, "User");
        assert_eq!((user.kind, user.line, user.end_line), (SymbolKind::Class, 1, 4));
        assert_eq!(find(&symbols, "Id").line, 5);
        assert_eq!((find(&symbols, "Color").line, find(&symbols, "Color").end_line), (6, 8));
        assert_eq!(find(&symbols, "Base").line, 9);
    }

    #[test]
    fn nested_class_method() {
        let source = "class Outer {\n  build() {\n    class Inner {\n      run(\n        a,\n        b\n      ) {\n      }\n    }\n  }\n  static create() {}\n}\n";
        let symbols = extract(Language::Script, source);
        assert_eq!(find(&symbols, "Outer").end_line, 12);
        let build = find(&symbols, "build");
        assert_eq!((build.kind, build.line, build.end_line), (SymbolKind::Method, 2, 10));
        assert_eq!(find(&symbols, "create").kind, SymbolKind::Method);
    }

    #[test]
    fn python_decorated_async_def() {
        let source = "MAX = 3\nclass Box:\n    def open(self):\n        pass\n\n    @cached\n    @retry(times=3)\n    async def fetch(\n        self,\n        url,\n    ):\n        return url\n\nasync def run(job):\n    pass\n";
        let symbols = extract(Language::Python, source);
        let fetch = find(&symbols, "fetch");
        assert_eq!(fetch.kind, SymbolKind::Method);
        assert_eq!(fetch.args, "self, url,");
        assert_eq!((fetch.line, fetch.end_line), (8, 12));
        assert_eq!(find(&symbols, "open").kind, SymbolKind::Method);
        assert_eq!(find(&symbols, "run").kind, SymbolKind::Function);
        assert_eq!(find(&symbols, "MAX").kind, SymbolKind::Const);
        assert_eq!(find(&symbols, "Box").end_line, 12);
    }

    #[test]
    fn rust_items() {
        let source = "pub struct Map {}\nimpl Map {\n    pub fn new(root: &Path) -> Self {\n    }\n}\npub const LIMIT: usize = 3;\nfn main() {}\n";
        assert_eq!(
            rendered(Language::Rust, source),
            vec!["class Map :1", "method new(root: &Path) :3", "const LIMIT :6", "fn main() :7"]
        );
    }

    #[test]
    fn rust_impl_method_with_where_clause() {
        let source = "struct Store<T> {\n    items: Vec<T>,\n}\n\nimpl<T> Store<T> {\n    pub fn find_all<K>(\n        &self,\n        key: K,\n    ) -> Vec<&T>\n    where\n        K: PartialEq<T>,\n        T: Clone,\n    {\n        Vec::new()\n    }\n}\n\ntrait Named {\n    fn name(&self) -> String;\n}\n";
        let symbols = extract(Language::Rust, source);
        let method = find(&symbols, "find_all");
        assert_eq!(method.kind, SymbolKind::Method);
        assert_eq!(method.args, "&self, key: K,");
        assert_eq!((method.line, method.end_line), (6, 15));
        assert_eq!(find(&symbols, "Store").end_line, 3);
        assert_eq!(find(&symbols, "name").kind, SymbolKind::Method);
    }

    #[test]
    fn local_helpers_inside_functions_are_skipped() {
        let source = "function outer() {\n  const inner = () => 1;\n  function deeper() {}\n}\n";
        assert_eq!(rendered(Language::Script, source), vec!["fn outer() :1"]);
    }

    #[test]
    fn syntax_errors_still_return_what_parses() {
        let source = "<?php\nfunction good() {\n}\nfunction broken( {{{\nclass Fine {\n}\n";
        let names: Vec<String> = extract(Language::Php, source).into_iter().map(|symbol| symbol.name).collect();
        assert!(names.contains(&"good".to_string()), "{names:?}");
    }

    #[test]
    fn css_top_level_selectors_only() {
        let source = ".card, .tile {\n  color: red;\n}\n@media (max-width: 600px) {\n  .card {\n  }\n}\n#main {\n}\n";
        assert_eq!(rendered(Language::Css, source), vec![".card, .tile :1", "#main :8"]);
    }

    #[test]
    fn css_multi_line_selector_and_end_line() {
        let source = ".a,\n.b {\n  color: red;\n}\n";
        let symbols = extract(Language::Css, source);
        assert_eq!(symbols[0].name, ".a, .b");
        assert_eq!((symbols[0].line, symbols[0].end_line), (1, 4));
    }

    #[test]
    fn language_comes_from_extension() {
        assert_eq!(Language::from_path(Path::new("a/b.PHP")), Some(Language::Php));
        assert_eq!(Language::from_path(Path::new("a/b.tsx")), Some(Language::Script));
        assert_eq!(Language::from_path(Path::new("a/b.png")), None);
    }
}
