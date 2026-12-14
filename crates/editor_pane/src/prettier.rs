//! Format on save with Prettier: the project's own copy (node_modules), else a global npm one.

use std::path::{Path, PathBuf};
use std::process::Command;

const SCRIPT_NAMES: [&str; 2] = ["prettier/bin/prettier.cjs", "prettier/bin-prettier.js"];

fn script_in(node_modules: &Path) -> Option<PathBuf> {
    SCRIPT_NAMES.iter().map(|name| node_modules.join(name)).find(|script| script.exists())
}

fn global_node_modules() -> Vec<PathBuf> {
    let mut folders = vec![PathBuf::from("C:/Program Files/nodejs/node_modules")];
    if let Ok(app_data) = std::env::var("APPDATA") {
        folders.push(PathBuf::from(app_data).join("npm/node_modules"));
    }
    folders
}

/// The Prettier script for `file`: nearest project `node_modules` first, then global.
pub fn script_for(file: &Path) -> Option<PathBuf> {
    let project_script = file.ancestors().skip(1).find_map(|folder| script_in(&folder.join("node_modules")));
    project_script.or_else(|| global_node_modules().iter().find_map(|folder| script_in(folder)))
}

/// Formatted text, Ok(None) when Prettier has no parser for this file type.
pub fn format(script: &Path, file: &Path, text: &str) -> Result<Option<String>, String> {
    let mut command = Command::new("node");
    command.arg(script).arg("--stdin-filepath").arg(file);
    if let Some(folder) = file.parent() {
        command.current_dir(folder);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt as _;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    let output = crate::process_limit::run_limited(command, Some(text.as_bytes().to_vec()), crate::process_limit::FORMATTER_LIMIT).map_err(|error| format!("prettier: {error}"))?;
    if output.status.success() {
        return Ok(Some(String::from_utf8_lossy(&output.stdout).into_owned()));
    }
    let error_text = String::from_utf8_lossy(&output.stderr);
    if error_text.contains("No parser could be inferred") {
        return Ok(None);
    }
    let first_line = error_text.lines().find(|line| !line.trim().is_empty()).unwrap_or("failed");
    Err(format!("prettier: {}", first_line.trim()))
}

#[cfg(test)]
mod tests {
    use super::script_in;
    use std::path::Path;

    /// Live check against a folder with prettier installed: `MIRAI_PRETTIER_TEST=<folder> cargo test -- --ignored`.
    #[::core::prelude::v1::test]
    #[ignore]
    fn live_formats_with_project_prettier() {
        let folder = std::path::PathBuf::from(std::env::var("MIRAI_PRETTIER_TEST").unwrap());
        let file = folder.join("sample.js");
        let script = super::script_for(&file).expect("prettier found");
        assert_eq!(super::format(&script, &file, "const a={b:1}").unwrap(), Some("const a = { b: 1 };\n".to_string()));
        assert_eq!(super::format(&script, &folder.join("x.unknownext"), "x").unwrap(), None);
    }

    #[::core::prelude::v1::test]
    fn no_script_in_missing_folder() {
        assert!(script_in(Path::new("Z:/no/such/node_modules")).is_none());
    }
}
