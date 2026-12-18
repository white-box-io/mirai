//! What the brain reads from one file without asking anyone: language, line count, purpose line
//! (the file's own top comment, docstring, heading or title) and the imports it names.

use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use regex::Regex;

pub const MAX_FILE_BYTES: u64 = 300 * 1024;
const MAX_PURPOSE_CHARS: usize = 240;

const SKIPPED_FOLDERS: &[&str] = &["vendor", "node_modules", "target", "dist", "build", ".git", ".mirai", "_ref", ".next", ".cache", "__pycache__", ".venv", "venv", ".idea", ".vscode"];
const SKIPPED_FILES: &[&str] = &["cargo.lock", "package-lock.json", "yarn.lock", "pnpm-lock.yaml", "composer.lock", ".env"];
const TEXT_EXTENSIONS: &[&str] = &[
    "rs", "php", "js", "jsx", "mjs", "cjs", "ts", "tsx", "py", "css", "scss", "html", "htm", "md", "json", "toml", "yaml", "yml", "sql", "sh", "ps1", "bat", "xml", "vue",
    "svelte", "go", "java", "c", "h", "cpp", "hpp", "cs", "rb", "kt", "swift", "lua", "ini", "txt",
];

/// Folders the brain never looks into, by name.
pub fn is_skipped_folder(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    SKIPPED_FOLDERS.contains(&lower.as_str()) || lower.starts_with("backup") || lower.ends_with("_backup") || lower.ends_with("-backup") || lower.ends_with(".bak") || lower == "old"
}

/// Every text file of the project the brain indexes: (path relative with `/`, full path, metadata).
pub fn walk(root: &Path) -> Vec<(String, PathBuf, std::fs::Metadata)> {
    let walker = ignore::WalkBuilder::new(root)
        .require_git(false)
        .hidden(false)
        .filter_entry(|entry| !(entry.file_type().is_some_and(|kind| kind.is_dir()) && entry.file_name().to_str().is_some_and(is_skipped_folder)))
        .build();
    let mut files = Vec::new();
    for entry in walker.flatten() {
        if !entry.file_type().is_some_and(|kind| kind.is_file()) {
            continue;
        }
        let path = entry.path();
        let relative = path.strip_prefix(root).unwrap_or(path).to_string_lossy().replace('\\', "/");
        if !is_indexed(&relative) {
            continue;
        }
        let Ok(metadata) = entry.metadata() else { continue };
        if metadata.len() > MAX_FILE_BYTES {
            continue;
        }
        files.push((relative, path.to_path_buf(), metadata));
    }
    files
}

/// True for a project file the brain keeps: a known text type, not a lock file, secret or minified bundle,
/// and not the brain's own Obsidian folder.
pub fn is_indexed(relative: &str) -> bool {
    let lower = relative.to_ascii_lowercase();
    let name = lower.rsplit('/').next().unwrap_or(&lower);
    if lower.starts_with("_memory/brain/") || SKIPPED_FILES.contains(&name) || name.contains(".min.") || name.starts_with(".env") {
        return false;
    }
    lower.split('/').rev().skip(1).all(|folder| !is_skipped_folder(folder)) && name.rsplit_once('.').is_some_and(|(_, extension)| TEXT_EXTENSIONS.contains(&extension))
}

pub fn modified_millis(metadata: &std::fs::Metadata) -> i64 {
    metadata.modified().ok().and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |elapsed| elapsed.as_millis() as i64)
}

/// FNV-1a of the file's bytes, as stored in `nodes.hash` (fits an SQLite integer).
pub fn hash(bytes: &[u8]) -> i64 {
    bytes.iter().fold(0xcbf29ce484222325_u64, |hash, byte| (hash ^ u64::from(*byte)).wrapping_mul(0x100000001b3)) as i64
}

/// Short language name used across the brain.
pub fn lang(relative: &str) -> &'static str {
    let extension = relative.rsplit_once('.').map(|(_, extension)| extension.to_ascii_lowercase()).unwrap_or_default();
    match extension.as_str() {
        "rs" => "rust",
        "php" => "php",
        "js" | "jsx" | "mjs" | "cjs" | "vue" | "svelte" => "js",
        "ts" | "tsx" => "ts",
        "py" => "python",
        "css" | "scss" => "css",
        "html" | "htm" => "html",
        "md" => "markdown",
        "json" => "json",
        "toml" => "toml",
        "yaml" | "yml" => "yaml",
        "sql" => "sql",
        "sh" | "ps1" | "bat" => "shell",
        _ => "other",
    }
}

/// What the file says about itself, in one line: Rust `//!`, a leading `/** */` or `//` block, a Python
/// docstring, a Markdown heading with its first line, or an HTML title. Empty when it says nothing.
pub fn purpose(lang: &str, text: &str) -> String {
    let found = match lang {
        "rust" => leading_lines(text, &["//!"]),
        "python" => docstring(text),
        "markdown" => markdown_summary(text),
        "html" => TITLE.captures(text).map(|found| found[1].to_string()).unwrap_or_default(),
        "js" | "ts" | "php" | "css" | "other" | "sql" => block_comment(text).unwrap_or_else(|| leading_lines(text, &["//", "--"])),
        "shell" => leading_lines(text, &["#", "::", "rem "]),
        _ => String::new(),
    };
    clean(&found)
}

static TITLE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?is)<title>\s*(.*?)\s*</title>").unwrap());

fn leading_lines(text: &str, markers: &[&str]) -> String {
    let mut lines = Vec::new();
    for line in text.lines().map(str::trim) {
        if line.is_empty() && lines.is_empty() || line == "<?php" || line.starts_with("#!") || line.starts_with("\"use ") || line.starts_with("'use ") {
            continue;
        }
        match markers.iter().find(|marker| line.to_ascii_lowercase().starts_with(*marker)) {
            Some(marker) => lines.push(line[marker.len()..].trim_start_matches(['/', '!', ' ']).to_string()),
            None => break,
        }
    }
    lines.join(" ")
}

fn block_comment(text: &str) -> Option<String> {
    let start = text.trim_start().trim_start_matches("<?php").trim_start();
    let body = start.strip_prefix("/*")?;
    let end = body.find("*/")?;
    let lines: Vec<&str> = body[..end].lines().map(|line| line.trim().trim_start_matches('*').trim()).filter(|line| !line.is_empty() && !line.starts_with('@')).collect();
    Some(lines.join(" "))
}

fn docstring(text: &str) -> String {
    let body = text.lines().skip_while(|line| line.starts_with('#') || line.trim().is_empty()).collect::<Vec<_>>().join("\n");
    let trimmed = body.trim_start_matches(['r', 'u']);
    for quote in ["\"\"\"", "'''"] {
        if let Some(rest) = trimmed.strip_prefix(quote) {
            return rest.split(quote).next().unwrap_or_default().to_string();
        }
    }
    String::new()
}

fn markdown_summary(text: &str) -> String {
    let mut lines = text.lines().map(str::trim).filter(|line| !line.is_empty() && !line.starts_with("---") && !line.starts_with("<!--"));
    let Some(first) = lines.next() else { return String::new() };
    let heading = first.trim_start_matches('#').trim();
    match lines.find(|line| !line.starts_with('#') && !line.starts_with('|') && !line.starts_with("```")) {
        Some(line) if first.starts_with('#') => format!("{heading}: {}", line.trim_start_matches(['-', '*', '>', ' '])),
        _ => heading.to_string(),
    }
}

/// One line, no licence boilerplate, cut at a word near the limit.
fn clean(text: &str) -> String {
    let line = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let lower = line.to_ascii_lowercase();
    if lower.starts_with("copyright") || lower.contains("spdx-license") || lower.contains("licensed under") {
        return String::new();
    }
    if line.chars().count() <= MAX_PURPOSE_CHARS {
        return line;
    }
    let cut: String = line.chars().take(MAX_PURPOSE_CHARS).collect();
    format!("{}…", cut.rsplit_once(' ').map_or(cut.as_str(), |(head, _)| head))
}

static RUST_MOD: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?m)^\s*(?:pub(?:\([^)]*\))?\s+)?mod\s+([a-z_][a-z0-9_]*)\s*;").unwrap());
static RUST_USE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?m)^\s*(?:pub(?:\([^)]*\))?\s+)?use\s+((?:crate|super)(?:::[A-Za-z_][A-Za-z0-9_]*)+)").unwrap());
static SCRIPT_IMPORT: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"(?:\bfrom\s+|\bimport\s*\(?\s*|\brequire\s*\(\s*)["'](\.{1,2}/[^"']+|/[^"']+)["']"#).unwrap());
static PHP_INCLUDE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"(?:require|include)(?:_once)?\s*\(?\s*(?:__DIR__\s*\.\s*)?["']([^"']+\.php)["']"#).unwrap());
static PHP_USE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?m)^\s*use\s+([A-Za-z_][A-Za-z0-9_]*(?:\\[A-Za-z_][A-Za-z0-9_]*)+)\s*(?:as\s+\w+\s*)?;").unwrap());
static PYTHON_IMPORT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?m)^\s*(?:from\s+(\.*[A-Za-z_][\w.]*|\.+)\s+import|import\s+([A-Za-z_][\w.]*))").unwrap());
static CSS_IMPORT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"@import\s+(?:url\()?["']([^"']+)["']"#).unwrap());
static HTML_LINK: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"(?:src|href)\s*=\s*["']([^"':?#]+\.(?:js|mjs|css|php|html))["']"#).unwrap());

/// The local imports a file names, as `kind:value` lines, resolved to files later (see `index::resolve`).
pub fn import_specs(lang: &str, text: &str) -> Vec<String> {
    let mut specs: Vec<String> = Vec::new();
    let mut add = |spec: String| {
        if !specs.contains(&spec) {
            specs.push(spec);
        }
    };
    match lang {
        "rust" => {
            RUST_MOD.captures_iter(text).for_each(|found| add(format!("mod:{}", &found[1])));
            RUST_USE.captures_iter(text).for_each(|found| add(format!("rs:{}", &found[1])));
        }
        "js" | "ts" => SCRIPT_IMPORT.captures_iter(text).for_each(|found| add(format!("rel:{}", &found[1]))),
        "php" => {
            // `__DIR__ . '/x.php'` is beside the file; a bare 'x.php' is tried beside the file, then from the root.
            PHP_INCLUDE.captures_iter(text).for_each(|found| {
                let beside = found[0].contains("__DIR__");
                add(if beside { format!("rel:./{}", found[1].trim_start_matches('/')) } else { format!("rel:{}", found[1].trim_start_matches('/')) })
            });
            PHP_USE.captures_iter(text).for_each(|found| add(format!("ns:{}", &found[1])));
            HTML_LINK.captures_iter(text).for_each(|found| add(format!("rel:{}", &found[1])));
        }
        "python" => PYTHON_IMPORT.captures_iter(text).for_each(|found| add(format!("py:{}", found.get(1).or(found.get(2)).map_or("", |module| module.as_str())))),
        "css" => CSS_IMPORT.captures_iter(text).for_each(|found| add(format!("rel:{}", &found[1]))),
        "html" => HTML_LINK.captures_iter(text).for_each(|found| add(format!("rel:{}", &found[1]))),
        _ => {}
    }
    specs
}

/// `snake_case` and `camelCase` names split into their words, for search.
pub fn name_words(name: &str) -> String {
    let mut words = String::new();
    let mut previous_lower = false;
    for character in name.chars() {
        if character == '_' || character == '-' {
            words.push(' ');
            previous_lower = false;
            continue;
        }
        if character.is_uppercase() && previous_lower {
            words.push(' ');
        }
        previous_lower = character.is_lowercase() || character.is_ascii_digit();
        words.push(character);
    }
    words
}
