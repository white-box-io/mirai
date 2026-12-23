//! VS Code ships the native `node-pty` next to its extension host, and some extensions require it from
//! `vscode.env.appRoot/node_modules/node-pty` as soon as they load (Gemini Code Assist does, and fails to activate
//! without it). The host bundle Mirai uses has no copy, so Mirai writes a small pipe-based stand-in there
//! (`node_pty_shim/index.js`). A real node-pty that someone put there is left alone.

use std::path::Path;

const INDEX_JS: &str = include_str!("node_pty_shim/index.js");
const PACKAGE_JSON: &str = r#"{
  "name": "node-pty",
  "version": "1.0.0-mirai",
  "description": "Mirai's pipe-based stand-in for node-pty",
  "main": "index.js",
  "miraiShim": true
}
"#;

/// Makes sure `<app_root>/node_modules/node-pty` can be required. Errors are not fatal: only the extensions that
/// need node-pty miss it.
pub fn ensure(app_root: &Path) -> std::io::Result<()> {
    let folder = app_root.join("node_modules").join("node-pty");
    let manifest = folder.join("package.json");
    if let Ok(text) = std::fs::read_to_string(&manifest) {
        if !text.contains("\"miraiShim\"") {
            // A real node-pty.
            return Ok(());
        }
    }
    std::fs::create_dir_all(&folder)?;
    write_if_changed(&manifest, PACKAGE_JSON)?;
    write_if_changed(&folder.join("index.js"), INDEX_JS)
}

fn write_if_changed(path: &Path, content: &str) -> std::io::Result<()> {
    if std::fs::read_to_string(path).is_ok_and(|existing| existing == content) {
        return Ok(());
    }
    std::fs::write(path, content)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_the_stand_in_but_keeps_a_real_node_pty() {
        let root = std::env::temp_dir().join(format!("mirai-node-pty-test-{}", std::process::id()));
        std::fs::remove_dir_all(&root).ok();
        ensure(&root).unwrap();
        let written = std::fs::read_to_string(root.join("node_modules/node-pty/index.js")).unwrap();
        std::fs::write(root.join("node_modules/node-pty/package.json"), r#"{"name":"node-pty","version":"1.1.0"}"#).unwrap();
        std::fs::write(root.join("node_modules/node-pty/index.js"), "real").unwrap();
        ensure(&root).unwrap();
        let kept = std::fs::read_to_string(root.join("node_modules/node-pty/index.js")).unwrap();
        std::fs::remove_dir_all(&root).ok();
        assert_eq!(written, INDEX_JS);
        assert_eq!(kept, "real");
    }
}
