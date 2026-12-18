//! Debug adapters Mirai can run: install the extension, then read where its debug server lives.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use serde_json::Value;

use crate::install::{install, installed_in, vscode_extensions_root};
use crate::jsonc::parse_jsonc;
use crate::manifest::{InstalledExtension, inside};

/// PHP debug adapter extension.
pub const PHP_DEBUG_ID: &str = "xdebug.php-debug";
/// JavaScript and TypeScript debug adapter extension.
pub const JS_DEBUG_ID: &str = "ms-vscode.js-debug";

/// An extension Mirai knows how to use as a debug adapter.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KnownAdapter {
    pub id: &'static str,
    pub label: &'static str,
}

/// The debug adapter extensions Mirai finds and installs.
pub fn known_adapters() -> &'static [KnownAdapter] {
    &[
        KnownAdapter { id: PHP_DEBUG_ID, label: "PHP" },
        KnownAdapter { id: JS_DEBUG_ID, label: "JavaScript/TypeScript" },
    ]
}

/// What an installed debug adapter extension provides.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdapterInfo {
    pub id: String,
    /// Every debug type in `contributes.debuggers`.
    pub debug_types: Vec<String>,
    /// Path to the adapter program inside the extension folder.
    pub program: PathBuf,
    /// JavaScript runtime that runs the adapter program.
    pub runtime: String,
}

/// Makes sure the adapter extension is installed, then reads its adapter info.
///
/// Blocks on the network (Open VSX) and disk when the extension is missing.
/// Call from a background thread, never the UI thread.
pub fn ensure_adapter(id: &str) -> Result<AdapterInfo> {
    if id == JS_DEBUG_ID { return crate::js_debug_dap::ensure_js_debug_dap(); }
    let root = vscode_extensions_root().context("could not find your home folder")?;
    ensure_adapter_with(&root, id, install)
}

fn ensure_adapter_with(
    root: &Path,
    id: &str,
    install_missing: impl FnOnce(&str) -> Result<InstalledExtension>,
) -> Result<AdapterInfo> {
    if let Some(extension) = installed_in(root).into_iter().find(|extension| extension.id == id) {
        return read_adapter(&extension);
    }
    let extension = install_missing(id).with_context(|| format!("installing debug adapter {id}"))?;
    read_adapter(&extension)
}

/// Reads adapter info for an extension already installed under `root`. Does no network work.
pub fn adapter_in(root: &Path, id: &str) -> Result<AdapterInfo> {
    let extension = installed_in(root)
        .into_iter()
        .find(|extension| extension.id == id)
        .with_context(|| format!("debug adapter {id} is not installed"))?;
    read_adapter(&extension)
}

/// Reads `contributes.debuggers` from an installed extension's `package.json`.
pub fn read_adapter(extension: &InstalledExtension) -> Result<AdapterInfo> {
    let path = extension.folder.join("package.json");
    let text = std::fs::read_to_string(&path).with_context(|| format!("reading {}", path.display()))?;
    let manifest = parse_jsonc(&text).with_context(|| format!("{} is not valid JSON", path.display()))?;
    parse_adapter(&extension.id, &extension.folder, &manifest)
}

fn parse_adapter(id: &str, folder: &Path, manifest: &Value) -> Result<AdapterInfo> {
    let debuggers = manifest
        .pointer("/contributes/debuggers")
        .and_then(Value::as_array)
        .context("package.json has no contributes.debuggers list")?;
    let mut debug_types: Vec<String> = Vec::new();
    let mut best_program: Option<(&Value, String)> = None;
    for debugger in debuggers {
        let Some(debug_type) = text_of(debugger, "type") else { continue };
        if !debug_types.iter().any(|known| known == debug_type) {
            debug_types.push(debug_type.to_string());
        }
        let Some(program) = text_of(debugger, "program") else { continue };
        let prefers_dap_server = program.replace('\\', "/").ends_with("dapDebugServer.js");
        if prefers_dap_server || best_program.is_none() {
            best_program = Some((debugger, program.to_string()));
        }
    }
    if debug_types.is_empty() {
        bail!("package.json contributes no debug adapter types");
    }
    let (entry, program) = best_program.context("package.json contributes no debug adapter program")?;
    let program_path = inside(folder, &program).with_context(|| format!("adapter program {program:?} is outside the extension folder"))?;
    let runtime = text_of(entry, "runtime").unwrap_or("node").to_string();
    Ok(AdapterInfo { id: id.to_string(), debug_types, program: program_path, runtime })
}

fn text_of<'a>(value: &'a Value, key: &str) -> Option<&'a str> {
    value.get(key).and_then(Value::as_str).map(str::trim).filter(|text| !text.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_folder;

    const PHP_MANIFEST: &str = r#"{
        "name": "php-debug",
        "publisher": "xdebug",
        "version": "1.0.0",
        "contributes": {
            "debuggers": [{
                "type": "php",
                "label": "PHP",
                "program": "./out/phpDebug.js",
                "runtime": "node"
            }]
        }
    }"#;

    const JS_MANIFEST: &str = r#"{
        "name": "js-debug",
        "publisher": "ms-vscode",
        "version": "1.0.0",
        "contributes": {
            "debuggers": [
                {"type": "pwa-node"}, {"type": "node"}, {"type": "pwa-chrome"},
                {"type": "chrome"}, {"type": "pwa-msedge"}, {"type": "msedge"}
            ]
        }
    }"#;

    #[test]
    fn knows_php_and_js_adapters() {
        let adapters = known_adapters();
        assert_eq!(adapters.len(), 2);
        assert_eq!(adapters[0].id, PHP_DEBUG_ID);
        assert_eq!(adapters[1].id, JS_DEBUG_ID);
    }

    #[test]
    fn parses_php_debug_manifest() {
        let folder = test_folder("adapter-php").join(PHP_DEBUG_ID);
        let manifest = parse_jsonc(PHP_MANIFEST).unwrap();
        let adapter = parse_adapter(PHP_DEBUG_ID, &folder, &manifest).unwrap();
        assert_eq!(adapter.id, PHP_DEBUG_ID);
        assert_eq!(adapter.debug_types, vec!["php"]);
        assert_eq!(adapter.program, folder.join("out").join("phpDebug.js"));
        assert_eq!(adapter.runtime, "node");
    }

    #[test]
    fn js_manifest_does_not_claim_to_ship_a_program() {
        let folder = test_folder("adapter-js").join(JS_DEBUG_ID);
        let manifest = parse_jsonc(JS_MANIFEST).unwrap();
        assert!(parse_adapter(JS_DEBUG_ID, &folder, &manifest).is_err());
    }

    #[test]
    fn refuses_missing_or_escaping_adapter_program() {
        let folder = Path::new("/ext/demo.adapter");
        let no_debuggers = parse_jsonc(r#"{"name": "x"}"#).unwrap();
        let no_program = parse_jsonc(r#"{"contributes": {"debuggers": [{"type": "php"}]}}"#).unwrap();
        let escaping = parse_jsonc(r#"{"contributes": {"debuggers": [{"type": "php", "program": "../evil.js"}]}}"#).unwrap();
        assert!(parse_adapter("demo.adapter", folder, &no_debuggers).is_err());
        assert!(parse_adapter("demo.adapter", folder, &no_program).is_err());
        assert!(parse_adapter("demo.adapter", folder, &escaping).is_err());
    }

    #[test]
    fn ensure_adapter_uses_existing_install_without_network() {
        let root = test_folder("adapter-existing");
        let folder = root.join(PHP_DEBUG_ID);
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("package.json"), PHP_MANIFEST).unwrap();
        let adapter = ensure_adapter_with(&root, PHP_DEBUG_ID, |_| panic!("must not install again")).unwrap();
        std::fs::remove_dir_all(&root).ok();
        assert_eq!(adapter.debug_types, vec!["php"]);
        assert_eq!(adapter.program, folder.join("out").join("phpDebug.js"));
    }
}
