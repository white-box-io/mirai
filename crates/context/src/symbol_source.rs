//! Finds symbols by name in a repo map and cuts out one symbol's source (for `@fn:name` mentions).

use crate::repo_map::RepoMap;
use crate::symbols::Symbol;

pub const MAX_SOURCE_LINES: usize = 200;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SymbolMatch {
    pub path: String,
    pub symbol: Symbol,
}

/// Symbols whose name starts with or contains `query` (case ignored). Prefix matches come first.
pub fn find(map: &RepoMap, query: &str, limit: usize) -> Vec<SymbolMatch> {
    let wanted = query.trim().to_lowercase();
    let mut prefix_matches = Vec::new();
    let mut inner_matches = Vec::new();
    for (path, entry) in map.files() {
        for symbol in &entry.symbols {
            let name = symbol.name.to_lowercase();
            let found = SymbolMatch { path: path.clone(), symbol: symbol.clone() };
            if name.starts_with(&wanted) {
                prefix_matches.push(found);
            } else if name.contains(&wanted) {
                inner_matches.push(found);
            }
        }
    }
    prefix_matches.extend(inner_matches);
    prefix_matches.truncate(limit);
    prefix_matches
}

/// First and last line (1-based, inclusive) of a symbol: from its line to the line before the next symbol, at most `max_lines`.
pub fn line_range(symbols: &[Symbol], start_line: usize, total_lines: usize, max_lines: usize) -> (usize, usize) {
    let next_start = symbols.iter().map(|symbol| symbol.line).filter(|line| *line > start_line).min();
    let natural_end = next_start.map_or(total_lines, |line| line - 1).max(start_line);
    let end = natural_end.min(total_lines).min(start_line + max_lines - 1);
    (start_line, end.max(start_line))
}

/// The lines `start..=end` (1-based) of `text`, joined with newlines.
pub fn lines_between(text: &str, start: usize, end: usize) -> String {
    text.lines().skip(start.saturating_sub(1)).take(end + 1 - start).collect::<Vec<_>>().join("\n")
}

/// A fenced code block headed by `path:line`, ready to put in a prompt.
pub fn code_block(path: &str, start_line: usize, source: &str) -> String {
    let language = path.rsplit('.').next().filter(|extension| !extension.contains('/')).unwrap_or("");
    format!("{path}:{start_line}\n```{language}\n{source}\n```")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::symbols::SymbolKind;

    fn symbol(name: &str, line: usize) -> Symbol {
        Symbol { kind: SymbolKind::Function, name: name.into(), args: String::new(), line, end_line: line }
    }

    #[test]
    fn range_stops_before_the_next_symbol() {
        let symbols = vec![symbol("a", 1), symbol("b", 10), symbol("c", 30)];
        assert_eq!(line_range(&symbols, 10, 50, MAX_SOURCE_LINES), (10, 29));
    }

    #[test]
    fn last_symbol_runs_to_the_end_of_the_file() {
        let symbols = vec![symbol("a", 1), symbol("b", 10)];
        assert_eq!(line_range(&symbols, 10, 25, MAX_SOURCE_LINES), (10, 25));
    }

    #[test]
    fn range_is_capped() {
        let symbols = vec![symbol("a", 1)];
        assert_eq!(line_range(&symbols, 1, 1000, 200), (1, 200));
    }

    #[test]
    fn lines_are_one_based_and_inclusive() {
        assert_eq!(lines_between("a\nb\nc\nd", 2, 3), "b\nc");
    }

    #[test]
    fn block_has_path_line_and_language() {
        assert_eq!(code_block("src/a.rs", 4, "fn a() {}"), "src/a.rs:4\n```rs\nfn a() {}\n```");
    }

    #[test]
    fn prefix_matches_come_before_inner_matches() {
        let folder = tempfile::tempdir().unwrap();
        std::fs::write(folder.path().join("a.js"), "function renderAll() {\n}\nfunction prerender() {\n}\n").unwrap();
        let map = RepoMap::scan(folder.path());
        let names: Vec<String> = find(&map, "render", 10).into_iter().map(|found| found.symbol.name).collect();
        assert_eq!(names, vec!["renderAll", "prerender"]);
    }
}
