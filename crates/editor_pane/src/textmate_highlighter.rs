//! Highlighting from the TextMate grammars of installed VS Code extensions, for languages that have no
//! tree-sitter grammar. Each line is tokenized from the state the line before ended in; after an edit the
//! lines from the edit on are tokenized again until a line ends in the state it ended in before.
//! A few milliseconds of that run while the edit is applied, the rest in small steps after it.
//! Kept apart from the Zed extension languages, so either side can be removed on its own.

use std::cell::{OnceCell, RefCell};
use std::collections::HashMap;
use std::ops::Range;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use gpui_component::input::{
    EditorState, FoldRange, HighlightStyleResolver, InputEdit, InputHighlighter, InputHighlighterFactory, Rope, RopeExt as _,
};
use gpui_kit::*;
use serde_json::Value;
use textmate::{Grammar, Registry, State};

/// Tokenizing done while an edit is applied, before the editor draws.
const SYNC_BUDGET: Duration = Duration::from_millis(4);
/// Each later step on the UI thread; the grammar's regexes are not `Send`.
const STEP_BUDGET: Duration = Duration::from_millis(6);

/// Tree-sitter first; a VS Code TextMate grammar for languages tree-sitter has no parser for.
pub(crate) fn highlighter_factory() -> InputHighlighterFactory {
    thread_local! {
        static FACTORY: OnceCell<InputHighlighterFactory> = const { OnceCell::new() };
    }
    FACTORY.with(|factory| {
        factory
            .get_or_init(|| {
                start_registry_scan();
                let tree_sitter = gpui_component::highlighter::tree_sitter_highlighter_factory();
                Rc::new(move |language: &str| {
                    tree_sitter(language).or_else(|| {
                        TextMateHighlighter::for_language(language).map(|highlighter| Box::new(highlighter) as Box<dyn InputHighlighter>)
                    })
                })
            })
            .clone()
    })
}

/// A code editor state whose highlighter falls back to VS Code grammars.
pub(crate) fn new_editor_state(window: &mut Window, cx: &mut Context<EditorState>) -> EditorState {
    let mut state = EditorState::new(window, cx);
    state.set_highlighter_factory(highlighter_factory(), cx);
    state
}

/// Scanned grammar manifests of installed VS Code extensions; filled by a background thread at startup.
static MANIFESTS: OnceLock<Vec<(PathBuf, Value)>> = OnceLock::new();
static SCAN_STARTED: AtomicBool = AtomicBool::new(false);

/// Starts the extension scan on a background thread once; the UI thread never reads extension folders.
pub(crate) fn start_registry_scan() {
    if SCAN_STARTED.swap(true, Ordering::SeqCst) {
        return;
    }
    std::thread::spawn(|| {
        let manifests = scan_manifests();
        let _ = vscode_ext::installed_languages();
        let _ = MANIFESTS.set(manifests);
    });
}

fn scan_manifests() -> Vec<(PathBuf, Value)> {
    vscode_ext::installed()
        .into_iter()
        .filter(|extension| !extension.contributes.grammars.is_empty())
        .filter_map(|extension| {
            let text = std::fs::read_to_string(extension.folder.join("package.json")).ok()?;
            let manifest = vscode_ext::jsonc::parse_jsonc(&text).ok()?;
            Some((extension.folder.clone(), checked_grammars(&manifest, &extension.contributes.grammars)))
        })
        .collect()
}

/// The compiled grammars, built once per thread from the scanned manifests.
fn registry(manifests: &[(PathBuf, Value)]) -> Rc<Registry> {
    thread_local! {
        static REGISTRY: OnceCell<Rc<Registry>> = const { OnceCell::new() };
    }
    REGISTRY.with(|registry| registry.get_or_init(|| Rc::new(build_registry(manifests))).clone())
}

fn build_registry(manifests: &[(PathBuf, Value)]) -> Registry {
    Registry::new(manifests.iter().map(|(folder, manifest)| (folder.as_path(), manifest)))
}

/// The manifest's grammar entries that vscode_ext accepted, so a grammar path can't point outside its extension.
fn checked_grammars(manifest: &Value, accepted: &[vscode_ext::GrammarContribution]) -> Value {
    let grammars: Vec<Value> = manifest["contributes"]["grammars"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|grammar| grammar["scopeName"].as_str().is_some_and(|scope| accepted.iter().any(|ok| ok.scope_name == scope)))
        .cloned()
        .collect();
    serde_json::json!({ "contributes": { "grammars": grammars } })
}

struct TextMateHighlighter {
    language: SharedString,
    lines: Rc<RefCell<Lines>>,
    step_task: Option<Task<()>>,
}

impl TextMateHighlighter {
    fn for_language(language: &str) -> Option<Self> {
        let manifests = MANIFESTS.get()?;
        let grammar = vscode_ext::installed_languages().grammar_for(language)?;
        let grammar = registry(manifests).grammar(grammar.language.as_deref()?)?;
        Some(Self { language: language.to_string().into(), lines: Rc::new(RefCell::new(Lines::new(grammar))), step_task: None })
    }

    fn finish(&mut self, done: bool, folding: bool, window: &mut Window, cx: &mut Context<EditorState>) {
        if done {
            self.step_task = None;
            return;
        }
        let lines = self.lines.clone();
        // Replacing the task drops the one before; the shared lines already know where to go on from.
        self.step_task = Some(cx.spawn_in(window, async move |entity, cx| {
            loop {
                cx.background_executor().timer(Duration::from_millis(1)).await;
                let done = lines.borrow_mut().tokenize(STEP_BUDGET);
                let folds = (done && folding).then(|| lines.borrow().fold_ranges());
                let updated = entity.update(cx, |state, cx| {
                    if let Some(folds) = folds {
                        state.apply_highlighter_fold_candidates(folds, cx);
                    }
                    cx.notify();
                });
                if done || updated.is_err() {
                    break;
                }
            }
        }));
    }
}

impl InputHighlighter for TextMateHighlighter {
    fn language(&self) -> SharedString {
        self.language.clone()
    }

    fn update(&mut self, edit: Option<InputEdit>, text: &Rope, folding: bool, window: &mut Window, cx: &mut Context<EditorState>) {
        let done = {
            let mut lines = self.lines.borrow_mut();
            lines.apply_edit(edit.as_ref(), text);
            lines.tokenize(SYNC_BUDGET)
        };
        self.finish(done, folding, window, cx);
    }

    fn update_batch(&mut self, edits: &[(InputEdit, Rope)], folding: bool, window: &mut Window, cx: &mut Context<EditorState>) {
        let done = {
            let mut lines = self.lines.borrow_mut();
            for (edit, text) in edits {
                lines.apply_edit(Some(edit), text);
            }
            lines.tokenize(SYNC_BUDGET)
        };
        self.finish(done, folding, window, cx);
    }

    fn styles(&self, range: &Range<usize>, resolver: &dyn HighlightStyleResolver) -> Vec<(Range<usize>, HighlightStyle)> {
        self.lines.borrow().styles(range, resolver)
    }

    fn fold_ranges(&self, _: &Rope) -> Vec<FoldRange> {
        self.lines.borrow().fold_ranges()
    }
}

/// Per-line tokens and end states of one document.
struct Lines {
    grammar: Rc<Grammar>,
    text: Rope,
    line_starts: Vec<usize>,
    /// The state each line ended in; `None` until tokenized.
    states: Vec<Option<State>>,
    /// Highlight names per line, with ranges inside the line.
    highlights: Vec<Vec<(Range<usize>, &'static str)>>,
    /// The first line still to tokenize; `states.len()` when all are done.
    dirty_from: usize,
    /// From this line on, a line that ends in its old state means the rest is still right.
    stable_from: usize,
    names: HashMap<String, Option<&'static str>>,
}

impl Lines {
    fn new(grammar: Rc<Grammar>) -> Self {
        Self {
            grammar,
            text: Rope::new(),
            line_starts: Vec::new(),
            states: Vec::new(),
            highlights: Vec::new(),
            dirty_from: 0,
            stable_from: 0,
            names: HashMap::new(),
        }
    }

    fn apply_edit(&mut self, edit: Option<&InputEdit>, text: &Rope) {
        let count = text.lines_len().max(1);
        match edit {
            Some(edit) if edit.start_position.row < self.states.len() => {
                let start = edit.start_position.row;
                let old_end = edit.old_end_position.row.min(self.states.len() - 1).max(start);
                let new_end = edit.new_end_position.row.max(start);
                let added = new_end - start + 1;
                self.states.splice(start..=old_end, std::iter::repeat_n(None, added));
                self.highlights.splice(start..=old_end, std::iter::repeat_n(Vec::new(), added));
                let removed = old_end - start + 1;
                if self.stable_from > old_end {
                    self.stable_from = self.stable_from + added - removed;
                }
                self.stable_from = self.stable_from.max(new_end + 1);
                self.dirty_from = self.dirty_from.min(start);
            }
            _ => self.reset(count),
        }
        if self.states.len() != count {
            self.reset(count);
        }
        self.text = text.clone();
        self.line_starts = (0..count).map(|row| text.line_start_offset(row)).collect();
    }

    fn reset(&mut self, count: usize) {
        self.states = vec![None; count];
        self.highlights = vec![Vec::new(); count];
        self.dirty_from = 0;
        self.stable_from = count;
    }

    /// Tokenizes dirty lines for about `budget`. True when no line is left.
    fn tokenize(&mut self, budget: Duration) -> bool {
        let started = Instant::now();
        let count = self.states.len();
        while self.dirty_from < count {
            let row = self.dirty_from;
            let line = self.text.slice_line(row).to_string();
            let line = line.strip_suffix('\r').unwrap_or(&line);
            let previous = if row == 0 { None } else { self.states[row - 1].clone() };
            let (highlights, state) = self.tokenize_line(line, previous.as_ref());
            let settled = row >= self.stable_from
                && matches!((&self.states[row], &state), (Some(old), Some(new)) if old.equals(new));
            self.states[row] = state;
            self.highlights[row] = highlights;
            self.dirty_from = if settled { count } else { row + 1 };
            if self.dirty_from < count && started.elapsed() >= budget {
                return false;
            }
        }
        self.stable_from = count;
        true
    }

    fn tokenize_line(&mut self, line: &str, previous: Option<&State>) -> (Vec<(Range<usize>, &'static str)>, Option<State>) {
        match self.grammar.tokenize_line(line, previous) {
            Ok((tokens, state)) => {
                let mut highlights: Vec<(Range<usize>, &'static str)> = Vec::new();
                for token in tokens {
                    let end = token.end.min(line.len());
                    if token.start >= end {
                        continue;
                    }
                    let scopes = token.scopes.names();
                    let name = scopes.iter().rev().find_map(|scope| *self.names.entry((*scope).to_string()).or_insert_with(|| highlight_name(scope)));
                    let Some(name) = name else { continue };
                    match highlights.last_mut() {
                        Some((last, last_name)) if last.end == token.start && *last_name == name => last.end = end,
                        _ => highlights.push((token.start..end, name)),
                    }
                }
                (highlights, Some(state))
            }
            // A line Oniguruma can't search keeps no colours; the next line goes on from the state before it.
            Err(_) => (Vec::new(), previous.cloned()),
        }
    }

    /// Gap-free style runs over `range`.
    fn styles(&self, range: &Range<usize>, resolver: &dyn HighlightStyleResolver) -> Vec<(Range<usize>, HighlightStyle)> {
        let mut runs = Vec::new();
        let mut cursor = range.start;
        let first = self.line_starts.partition_point(|start| *start <= range.start).saturating_sub(1);
        for (row, line_start) in self.line_starts.iter().enumerate().skip(first) {
            if *line_start >= range.end {
                break;
            }
            for (local, name) in self.highlights.get(row).into_iter().flatten() {
                let start = (line_start + local.start).max(cursor);
                let end = (line_start + local.end).min(range.end);
                if start >= end {
                    continue;
                }
                if cursor < start {
                    runs.push((cursor..start, HighlightStyle::default()));
                }
                runs.push((start..end, resolver.style(name).unwrap_or_default()));
                cursor = end;
            }
        }
        if cursor < range.end {
            runs.push((cursor..range.end, HighlightStyle::default()));
        }
        runs
    }

    /// Fold candidates from braces that are not inside strings or comments.
    fn fold_ranges(&self) -> Vec<FoldRange> {
        let mut open: Vec<usize> = Vec::new();
        let mut folds = Vec::new();
        for row in 0..self.states.len() {
            let line = self.text.slice_line(row).to_string();
            let quiet = &self.highlights[row];
            for (index, character) in line.char_indices() {
                if !matches!(character, '{' | '}' | '[' | ']') {
                    continue;
                }
                let in_text = quiet.iter().any(|(range, name)| range.contains(&index) && (name.starts_with("string") || name.starts_with("comment")));
                if in_text {
                    continue;
                }
                if matches!(character, '{' | '[') {
                    open.push(row);
                } else if let Some(start) = open.pop()
                    && row.saturating_sub(start) >= 2
                {
                    folds.push(FoldRange::new(start, row));
                }
            }
        }
        folds.sort_by_key(|fold| fold.start_line);
        folds.dedup_by_key(|fold| fold.start_line);
        folds
    }
}

/// The theme's highlight name for a TextMate scope, or `None` to let an enclosing scope decide.
/// Follows the scope-to-name table of gpui-component's syntect highlighter.
fn highlight_name(scope: &str) -> Option<&'static str> {
    let is = |prefix: &str| scope == prefix || scope.strip_prefix(prefix).is_some_and(|rest| rest.starts_with('.'));
    let name = if is("punctuation.definition.string") || is("punctuation.definition.comment") || is("invalid") || is("meta") || is("source") || is("text") {
        return None;
    } else if is("comment.block.documentation") || is("comment.line.documentation") {
        "comment.doc"
    } else if is("comment") {
        "comment"
    } else if is("constant.character.escape") {
        "string.escape"
    } else if is("string.regexp") {
        "string.regex"
    } else if is("string") {
        "string"
    } else if is("constant.numeric") {
        "number"
    } else if is("constant.language.boolean") {
        "boolean"
    } else if is("constant") || is("support.constant") || is("entity.name.constant") {
        "constant"
    } else if is("keyword.operator") {
        "operator"
    } else if is("keyword.control.import") || is("meta.preprocessor") {
        "preproc"
    } else if is("keyword") || is("storage.modifier") {
        "keyword"
    } else if is("storage.type") {
        // `fn`, `class` and `let` declare things, `int` and `bool` are types. Only the words after
        // `storage.type` count, so the `type` in the prefix itself doesn't make every one a keyword.
        const DECLARATIONS: [&str; 13] = ["class", "enum", "function", "impl", "interface", "module", "namespace", "struct", "trait", "type", "let", "var", "const"];
        let rest = scope.strip_prefix("storage.type").unwrap_or_default();
        if rest.split('.').any(|word| DECLARATIONS.contains(&word) || word == "fn" || word == "def") { "keyword" } else { "type" }
    } else if is("entity.name.function") || is("support.function") || is("variable.function") || is("meta.function-call") {
        "function"
    } else if is("entity.name.type")
        || is("entity.name.class")
        || is("entity.name.struct")
        || is("entity.name.enum")
        || is("entity.name.trait")
        || is("entity.name.interface")
        || is("entity.other.inherited-class")
        || is("support.type")
        || is("support.class")
    {
        "type"
    } else if is("entity.name.tag") {
        "tag"
    } else if is("entity.other.attribute-name") {
        "attribute"
    } else if is("entity.name.label") {
        "label"
    } else if is("entity.name.section") || is("markup.heading") {
        "title"
    } else if is("variable.language") {
        "variable.special"
    } else if is("variable.other.member") || is("variable.other.property") || is("support.variable.property") || is("meta.mapping.key") {
        "property"
    } else if is("variable") {
        "variable"
    } else if is("markup.bold") {
        "emphasis.strong"
    } else if is("markup.italic") {
        "emphasis"
    } else if is("markup.underline.link") {
        "link_uri"
    } else if is("markup.raw") {
        "text.literal"
    } else if is("markup.list") {
        "punctuation.list_marker"
    } else if is("punctuation.section") || is("punctuation.definition.block") {
        "punctuation.bracket"
    } else if is("punctuation.separator") || is("punctuation.terminator") {
        "punctuation.delimiter"
    } else if is("punctuation") {
        "punctuation"
    } else {
        return None;
    };
    Some(name)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A grammar with line comments, strings and a block comment that spans lines.
    fn test_grammar() -> Rc<Grammar> {
        static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let unique = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let folder = std::env::temp_dir().join(format!("mirai-textmate-test-{}-{unique}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let grammar = r#"{
            "scopeName": "source.demo",
            "patterns": [
                { "match": "//.*$", "name": "comment.line.demo" },
                { "begin": "/\\*", "end": "\\*/", "name": "comment.block.demo" },
                { "match": "\"[^\"]*\"", "name": "string.quoted.double.demo" },
                { "match": "\\b(let|if)\\b", "name": "keyword.control.demo" },
                { "match": "\\b[0-9]+\\b", "name": "constant.numeric.demo" }
            ]
        }"#;
        std::fs::write(folder.join("demo.json"), grammar).unwrap();
        let manifest = serde_json::json!({ "contributes": { "grammars": [{ "language": "demo", "scopeName": "source.demo", "path": "./demo.json" }] } });
        let registry = Registry::new([(folder.as_path(), &manifest)]);
        registry.grammar("demo").expect("demo grammar")
    }

    fn names(lines: &Lines) -> Vec<Vec<(String, &'static str)>> {
        (0..lines.states.len())
            .map(|row| {
                let text = lines.text.slice_line(row).to_string();
                lines.highlights[row].iter().map(|(range, name)| (text[range.clone()].to_string(), *name)).collect()
            })
            .collect()
    }

    #[::core::prelude::v1::test]
    fn scopes_map_to_theme_names() {
        assert_eq!(highlight_name("keyword.control.rust"), Some("keyword"));
        assert_eq!(highlight_name("storage.type.function.python"), Some("keyword"));
        assert_eq!(highlight_name("storage.type.int.c"), Some("type"));
        assert_eq!(highlight_name("comment.block.documentation.js"), Some("comment.doc"));
        assert_eq!(highlight_name("punctuation.definition.string.begin"), None);
        assert_eq!(highlight_name("meta.block"), None);
        assert_eq!(highlight_name("keywordish"), None);
    }

    #[::core::prelude::v1::test]
    fn a_whole_document_is_tokenized_line_by_line() {
        let mut lines = Lines::new(test_grammar());
        lines.apply_edit(None, &Rope::from("let x = 1 // one\n/* a\nlet b */ \"s\"\n"));
        assert!(lines.tokenize(Duration::from_secs(5)));
        let names = names(&lines);
        assert_eq!(names[0], [("let".to_string(), "keyword"), ("1".to_string(), "number"), ("// one".to_string(), "comment")]);
        assert_eq!(names[1], [("/* a".to_string(), "comment")]);
        assert_eq!(names[2], [("let b */".to_string(), "comment"), ("\"s\"".to_string(), "string")]);
    }

    #[::core::prelude::v1::test]
    fn an_edit_retokenizes_from_its_line_until_states_settle() {
        let mut lines = Lines::new(test_grammar());
        let before = Rope::from("let a\nlet b\nlet c\n");
        lines.apply_edit(None, &before);
        assert!(lines.tokenize(Duration::from_secs(5)));
        // Opening a block comment on line 0 turns every later line into comment.
        let after = Rope::from("let a /*\nlet b\nlet c\n");
        let edit = InputEdit {
            start_byte: 5,
            old_end_byte: 5,
            new_end_byte: 8,
            start_position: gpui_component::input::Point::new(0, 5),
            old_end_position: gpui_component::input::Point::new(0, 5),
            new_end_position: gpui_component::input::Point::new(0, 8),
        };
        lines.apply_edit(Some(&edit), &after);
        assert!(lines.tokenize(Duration::from_secs(5)));
        let names = names(&lines);
        assert_eq!(names[1], [("let b".to_string(), "comment")]);
        assert_eq!(names[2], [("let c".to_string(), "comment")]);
    }

    #[::core::prelude::v1::test]
    fn styles_cover_the_range_without_gaps() {
        struct Plain;
        impl HighlightStyleResolver for Plain {
            fn style(&self, _: &str) -> Option<HighlightStyle> {
                Some(HighlightStyle::default())
            }
        }
        let mut lines = Lines::new(test_grammar());
        lines.apply_edit(None, &Rope::from("let a = 1\n\"s\" 2\n"));
        lines.tokenize(Duration::from_secs(5));
        let runs = lines.styles(&(2..14), &Plain);
        assert_eq!(runs.first().map(|run| run.0.start), Some(2));
        assert_eq!(runs.last().map(|run| run.0.end), Some(14));
        assert!(runs.windows(2).all(|pair| pair[0].0.end == pair[1].0.start));
    }

    #[::core::prelude::v1::test]
    fn braces_in_strings_and_comments_do_not_fold() {
        let mut lines = Lines::new(test_grammar());
        lines.apply_edit(None, &Rope::from("let a {\n\"}\" // }\n1\n}\n"));
        lines.tokenize(Duration::from_secs(5));
        assert_eq!(lines.fold_ranges(), [FoldRange::new(0, 3)]);
    }
}
