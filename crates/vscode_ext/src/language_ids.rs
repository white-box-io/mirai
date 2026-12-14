//! VS Code language ids to the names Mirai's highlighter and snippets use.

/// The Mirai language name for a VS Code language id.
pub fn mirai_language_name(vscode_id: &str) -> String {
    let id = vscode_id.to_lowercase();
    let name = match id.as_str() {
        "shellscript" | "dockerfile" => "bash",
        "javascriptreact" => "javascript",
        "typescriptreact" => "tsx",
        "jsonc" | "json5" => "json",
        "scss" | "less" => "css",
        "objective-c" => "c",
        "objective-cpp" => "cpp",
        _ => return id,
    };
    name.to_string()
}

/// Every VS Code id that maps onto the Mirai name, the name itself included.
pub fn vscode_ids_for(mirai_name: &str) -> Vec<String> {
    let mut ids = vec![mirai_name.to_lowercase()];
    let extra: &[&str] = match mirai_name {
        "bash" => &["shellscript", "dockerfile"],
        "javascript" => &["javascriptreact"],
        "tsx" => &["typescriptreact"],
        "json" => &["jsonc", "json5"],
        "css" => &["scss", "less"],
        "c" => &["objective-c"],
        "cpp" => &["objective-cpp"],
        _ => &[],
    };
    ids.extend(extra.iter().map(|id| id.to_string()));
    ids
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_known_ids_and_lowercases_the_rest() {
        assert_eq!(mirai_language_name("shellscript"), "bash");
        assert_eq!(mirai_language_name("typescriptreact"), "tsx");
        assert_eq!(mirai_language_name("jsonc"), "json");
        assert_eq!(mirai_language_name("Nim"), "nim");
        assert_eq!(mirai_language_name("rust"), "rust");
    }

    #[test]
    fn reverse_lookup_includes_aliases() {
        assert!(vscode_ids_for("bash").contains(&"shellscript".to_string()));
        assert_eq!(vscode_ids_for("nim"), vec!["nim".to_string()]);
    }
}
