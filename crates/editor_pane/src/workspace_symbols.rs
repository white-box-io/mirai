use lsp_client::{LspClient, WorkspaceSymbolHit};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, SystemTime};

const MAX_FILES: usize = 3000;
const MAX_HITS: usize = 200;
const CACHE_LIMIT: usize = 256;

pub struct WorkspaceSymbolContext {
    pub root: PathBuf,
    pub clients: Vec<Arc<LspClient>>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct WorkspaceSymbolResult {
    pub name: String,
    pub kind: lsp_types::SymbolKind,
    pub container: Option<String>,
    pub path: PathBuf,
    pub range: Option<lsp_types::Range>,
}

type Cache = Mutex<Vec<(PathBuf, SystemTime, Vec<WorkspaceSymbolResult>)>>;
static CACHE: OnceLock<Cache> = OnceLock::new();

pub fn search_workspace_symbols(context: &WorkspaceSymbolContext, query: &str) -> Vec<WorkspaceSymbolResult> {
    let mut results = Vec::new();
    let mut answered = false;
    for client in &context.clients {
        if !client.is_alive() { continue; }
        let (tx, rx) = std::sync::mpsc::channel();
        let client = client.clone();
        let query = query.to_string();
        std::thread::spawn(move || { let _ = tx.send(client.workspace_symbols(&query)); });
        if let Ok(Ok(mut hits)) = rx.recv_timeout(Duration::from_millis(300)) { answered = true; results.append(&mut hits); }
    }
    if !answered { results = fallback_scan(&context.root, query); }
    rank_and_dedupe(results, query)
}

fn rank_and_dedupe(hits: Vec<WorkspaceSymbolHit>, query: &str) -> Vec<WorkspaceSymbolResult> {
    let mut seen = HashSet::new();
    let mut ranked: Vec<_> = hits.into_iter().filter_map(|hit| {
        let line = hit.range.as_ref().map(|range| range.start.line).unwrap_or(0);
        if !seen.insert((hit.name.clone(), hit.path.clone(), line)) { return None; }
        let score = vscode_fuzzy::scorer::score_fuzzy(&hit.name, query, &query.to_lowercase(), true).0;
        (query.is_empty() || score > 0).then_some((score, WorkspaceSymbolResult { name: hit.name, kind: hit.kind, container: hit.container, path: hit.path, range: hit.range }))
    }).collect();
    ranked.sort_by(|a,b| b.0.cmp(&a.0).then_with(|| a.1.name.cmp(&b.1.name)).then_with(|| a.1.path.cmp(&b.1.path)));
    ranked.into_iter().take(MAX_HITS).map(|(_, hit)| hit).collect()
}

fn fallback_scan(root: &Path, query: &str) -> Vec<WorkspaceSymbolHit> {
    let mut files = Vec::new();
    collect_files(root, &mut files);
    let mut hits = Vec::new();
    for path in files.into_iter().take(MAX_FILES) {
        let Ok(metadata) = std::fs::metadata(&path) else { continue };
        let Ok(modified) = metadata.modified() else { continue };
        let cached = CACHE.get_or_init(|| Mutex::new(Vec::new())).lock().unwrap_or_else(|error| error.into_inner()).iter().find(|(cached_path, mtime, _)| *cached_path == path && *mtime == modified).map(|(_, _, hits)| hits.clone());
        let symbols = cached.unwrap_or_else(|| {
            let Ok(text) = std::fs::read_to_string(&path) else { return Vec::new() };
            let symbols = crate::symbols::scan_text(&path, &text).into_iter().map(|symbol| WorkspaceSymbolResult {
                name: symbol.name, kind: symbol_kind(symbol.kind), container: None, path: path.clone(),
                range: Some(lsp_types::Range::new(lsp_types::Position::new(symbol.line.saturating_sub(1), 0), lsp_types::Position::new(symbol.line.saturating_sub(1), 0))),
            }).collect::<Vec<_>>();
            let mut cache = CACHE.get_or_init(|| Mutex::new(Vec::new())).lock().unwrap_or_else(|error| error.into_inner());
            cache.retain(|(cached_path, _, _)| cached_path != &path);
            cache.push((path.clone(), modified, symbols.clone()));
            if cache.len() > CACHE_LIMIT { cache.remove(0); }
            symbols
        });
        hits.extend(symbols.into_iter().filter(|hit| hit.name.to_lowercase().contains(&query.to_lowercase())).map(|hit| WorkspaceSymbolHit { name: hit.name, kind: hit.kind, container: hit.container, path: hit.path, range: hit.range }));
    }
    hits
}

fn symbol_kind(kind: &str) -> lsp_types::SymbolKind {
    match kind { "function" => lsp_types::SymbolKind::FUNCTION, "struct" => lsp_types::SymbolKind::STRUCT, "enum" => lsp_types::SymbolKind::ENUM, "interface" => lsp_types::SymbolKind::INTERFACE, "class" => lsp_types::SymbolKind::CLASS, "module" => lsp_types::SymbolKind::MODULE, "type" => lsp_types::SymbolKind::TYPE_PARAMETER, "heading" => lsp_types::SymbolKind::STRING, _ => lsp_types::SymbolKind::VARIABLE }
}

fn collect_files(folder: &Path, files: &mut Vec<PathBuf>) {
    if files.len() >= MAX_FILES { return; }
    let Ok(entries) = std::fs::read_dir(folder) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            if path.file_name().and_then(|name| name.to_str()).is_some_and(|name| matches!(name, "target" | "node_modules" | "dist" | ".git" | "vendor")) { continue; }
            collect_files(&path, files);
        } else if path.extension().is_some_and(|extension| matches!(extension.to_string_lossy().as_ref(), "rs" | "js" | "jsx" | "ts" | "tsx" | "php" | "py" | "go" | "java" | "md" | "markdown")) { files.push(path); }
        if files.len() >= MAX_FILES { break; }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hit(name: &str, path: &str, line: u32) -> WorkspaceSymbolHit {
        WorkspaceSymbolHit { name: name.into(), kind: lsp_types::SymbolKind::FUNCTION, container: None, path: path.into(), range: Some(lsp_types::Range::new(lsp_types::Position::new(line, 0), lsp_types::Position::new(line, 0))) }
    }

    #[test]
    fn ranks_and_deduplicates_hits() {
        let ranked = rank_and_dedupe(vec![hit("fooBar", "a.rs", 0), hit("fooBar", "a.rs", 0), hit("foo", "b.rs", 0)], "fb");
        assert_eq!(ranked.len(), 1);
        assert_eq!(ranked[0].name, "fooBar");
    }

    #[test]
    fn scans_project_files_for_fallback_symbols() {
        let folder = std::env::temp_dir().join(format!("mirai-symbols-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(folder.join("target")).unwrap();
        std::fs::write(folder.join("lib.rs"), "pub fn find_me() {}\n").unwrap();
        std::fs::write(folder.join("target/ignored.rs"), "fn find_me() {}\n").unwrap();
        let hits = fallback_scan(&folder, "find");
        let _ = std::fs::remove_dir_all(&folder);
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].name, "find_me");
    }
}
