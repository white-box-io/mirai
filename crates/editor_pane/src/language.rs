//! File extension to the highlighter's language name.

use std::path::Path;

pub fn name_for(path: &Path) -> &'static str {
    // Handle files without extensions (like Dockerfile)
    if let Some(name) = path.file_name().and_then(|n| n.to_str()) {
        match name {
            "Dockerfile" => return "bash", // Use bash highlighting for Dockerfile
            _ => {}
        }
    }
    
    let extension = path.extension().map(|extension| extension.to_string_lossy().to_lowercase()).unwrap_or_default();
    match extension.as_str() {
        "rs" => "rust",
        "js" | "mjs" | "cjs" | "jsx" => "javascript",
        "ts" => "typescript",
        "tsx" => "tsx",
        "json" | "jsonc" => "json",
        "md" | "markdown" => "markdown",
        "py" => "python",
        "php" | "phtml" => "php",
        "html" | "htm" => "html",
        "css" | "scss" => "css",
        "toml" => "toml",
        "yaml" | "yml" => "yaml",
        "sh" | "bash" => "bash",
        "c" | "h" => "c",
        "cpp" | "cc" | "hpp" => "cpp",
        "java" => "java",
        "go" => "go",
        "rb" => "ruby",
        "sql" => "sql",
        "lua" => "lua",
        "kt" | "kts" => "kotlin",
        "swift" => "swift",
        "cs" => "csharp",
        "svelte" => "svelte",
        "xml" | "svg" => "html", // Use HTML highlighting for XML/SVG (similar structure)
        "dockerfile" => "bash",
        _ => extension_language(path).or_else(|| crate::vscode_languages::language_for_path(path)).unwrap_or("text"),
    }
}

/// Languages that Mirai highlights and configures itself; VS Code extensions don't override them.
const BUILT_IN: &[&str] = &[
    "rust", "javascript", "typescript", "tsx", "json", "markdown", "python", "php", "html", "css", "toml", "yaml", "bash",
    "c", "cpp", "java", "go", "ruby", "sql", "lua", "kotlin", "swift", "csharp", "svelte",
];

pub(crate) fn is_built_in(language: &str) -> bool {
    BUILT_IN.contains(&language)
}

/// A language from an installed Zed extension. Names are interned once, so they live as long as the app.
fn extension_language(path: &Path) -> Option<&'static str> {
    use std::collections::HashSet;
    use std::sync::{Mutex, OnceLock};
    static NAMES: OnceLock<Mutex<HashSet<&'static str>>> = OnceLock::new();
    let name = extension_languages::language_name_for_path(path)?;
    let mut names = NAMES.get_or_init(Default::default).lock().unwrap();
    if let Some(known) = names.get(name.as_str()) {
        return Some(known);
    }
    let interned: &'static str = Box::leak(name.into_boxed_str());
    names.insert(interned);
    Some(interned)
}
