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
        _ => crate::vscode_languages::language_for_path(path).unwrap_or("text"),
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
