//! Which language server serves which file type, and where its program is.

use std::path::PathBuf;
use std::process::{Command, Stdio};

pub struct ServerCandidate {
    pub name: &'static str,
    pub command: &'static str,
    pub args: &'static [&'static str],
}

/// A language group: one server (the first candidate found on PATH) per group and project root.
pub struct Language {
    pub name: &'static str,
    pub candidates: &'static [ServerCandidate],
}

const fn candidate(name: &'static str, command: &'static str, args: &'static [&'static str]) -> ServerCandidate {
    ServerCandidate { name, command, args }
}

const LANGUAGES: &[Language] = &[
    Language { name: "rust", candidates: &[candidate("rust-analyzer", "rust-analyzer", &[])] },
    Language { name: "php", candidates: &[candidate("intelephense", "intelephense", &["--stdio"])] },
    Language { name: "typescript", candidates: &[candidate("typescript-language-server", "typescript-language-server", &["--stdio"])] },
    Language {
        name: "python",
        candidates: &[candidate("pyright", "pyright-langserver", &["--stdio"]), candidate("pylsp", "pylsp", &[])],
    },
    Language { name: "css", candidates: &[candidate("vscode-css-language-server", "vscode-css-language-server", &["--stdio"])] },
    Language { name: "html", candidates: &[candidate("vscode-html-language-server", "vscode-html-language-server", &["--stdio"])] },
    Language { name: "json", candidates: &[candidate("vscode-json-language-server", "vscode-json-language-server", &["--stdio"])] },
];

/// Every language group, in the order the settings page lists them.
pub fn languages() -> &'static [Language] {
    LANGUAGES
}

fn language_named(name: &str) -> Option<&'static Language> {
    LANGUAGES.iter().find(|language| language.name == name)
}

pub fn language_for_extension(extension: &str) -> Option<&'static Language> {
    let group = match extension.to_lowercase().as_str() {
        "rs" => "rust",
        "php" | "phtml" => "php",
        "js" | "mjs" | "cjs" | "jsx" | "ts" | "tsx" => "typescript",
        "py" => "python",
        "css" | "scss" => "css",
        "html" | "htm" => "html",
        "json" | "jsonc" => "json",
        _ => return None,
    };
    language_named(group)
}

/// The `languageId` sent in `didOpen`.
pub fn language_id_for_extension(extension: &str) -> &'static str {
    match extension.to_lowercase().as_str() {
        "rs" => "rust",
        "php" | "phtml" => "php",
        "js" | "mjs" | "cjs" => "javascript",
        "jsx" => "javascriptreact",
        "ts" => "typescript",
        "tsx" => "typescriptreact",
        "py" => "python",
        "css" => "css",
        "scss" => "scss",
        "html" | "htm" => "html",
        "jsonc" => "jsonc",
        _ => "json",
    }
}

/// The first candidate whose program is on PATH.
pub fn pick_server(language: &Language) -> Option<(&'static ServerCandidate, PathBuf)> {
    language.candidates.iter().find_map(|candidate| find_on_path(candidate.command).map(|program| (candidate, program)))
}

/// `where` lists every match; npm leaves a script without extension first, which cannot be started.
pub fn find_on_path(command: &str) -> Option<PathBuf> {
    let mut finder = Command::new("where");
    finder.arg(command).stdin(Stdio::null()).stderr(Stdio::null());
    hide_console_window(&mut finder);
    let output = finder.output().ok().filter(|output| output.status.success())?;
    String::from_utf8_lossy(&output.stdout).lines().map(|line| PathBuf::from(line.trim())).find(|path| is_startable(path))
}

fn is_startable(path: &std::path::Path) -> bool {
    let extension = path.extension().map(|extension| extension.to_string_lossy().to_lowercase());
    matches!(extension.as_deref(), Some("exe" | "cmd" | "bat" | "com"))
}

#[cfg(windows)]
pub(crate) fn hide_console_window(command: &mut Command) {
    use std::os::windows::process::CommandExt as _;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    command.creation_flags(CREATE_NO_WINDOW);
}

#[cfg(not(windows))]
pub(crate) fn hide_console_window(_: &mut Command) {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extensions_map_to_one_group_per_server() {
        assert_eq!(language_for_extension("rs").unwrap().name, "rust");
        for extension in ["js", "jsx", "ts", "TSX"] {
            assert_eq!(language_for_extension(extension).unwrap().name, "typescript");
        }
        assert_eq!(language_for_extension("scss").unwrap().name, "css");
        assert!(language_for_extension("md").is_none());
    }

    #[test]
    fn python_prefers_pyright_then_pylsp() {
        let names: Vec<_> = language_for_extension("py").unwrap().candidates.iter().map(|candidate| candidate.name).collect();
        assert_eq!(names, ["pyright", "pylsp"]);
    }

    #[test]
    fn language_ids_follow_the_file_type() {
        assert_eq!(language_id_for_extension("tsx"), "typescriptreact");
        assert_eq!(language_id_for_extension("mjs"), "javascript");
    }

    #[test]
    fn only_startable_files_are_taken_from_where() {
        assert!(is_startable(std::path::Path::new(r"C:\npm\tsserver.cmd")));
        assert!(!is_startable(std::path::Path::new(r"C:\npm\tsserver")));
    }
}
