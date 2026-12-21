//! What starting the host needs, found off the UI thread: the host bundle (`MIRAI_EXTHOST_APP`, default
//! `~/.mirai/exthost/app`), Node 22.10 or newer (`MIRAI_EXTHOST_NODE`, Mirai's own copy, or PATH), and the installed
//! VS Code extensions that have code (`~/.mirai/vscode-extensions`).

use std::path::PathBuf;

use serde_json::Map;
use vscode_exthost::node::{self, Search};
use vscode_exthost::scan::{ScannedExtension, scan_extension};
use vscode_exthost::supervisor::Config;
use vscode_exthost::{Runtime, VSCODE_API_VERSION};

pub fn bundle_folder() -> PathBuf {
    std::env::var_os("MIRAI_EXTHOST_APP").map(PathBuf::from).unwrap_or_else(|| paths::mirai_dir().join("exthost").join("app"))
}

/// VS Code's webview host page inside the bundle.
pub fn webview_pre_folder() -> PathBuf {
    bundle_folder().join("src").join("vs").join("workbench").join("contrib").join("webview").join("browser").join("pre")
}

/// Every installed extension the host can load, the ones without code too (their settings and views count).
pub fn scan_installed() -> Vec<ScannedExtension> {
    vscode_ext::installed().iter().filter_map(|installed| scan_extension(&installed.folder, false).ok()).collect()
}

/// Blocking disk and process work; call it off the UI thread. `Err` says why the host stays off.
pub fn prepare(folders: Vec<PathBuf>) -> Result<Config, String> {
    let app_root = bundle_folder();
    let entry = app_root.join("out-exthost").join("bootstrap-exthost.js");
    if !entry.is_file() {
        return Err(format!("no extension host bundle at {}", entry.display()));
    }
    let extensions = scan_installed();
    if !extensions.iter().any(ScannedExtension::has_code) {
        return Err("no installed VS Code extension has code".to_string());
    }
    let search = Search { explicit: std::env::var_os("MIRAI_EXTHOST_NODE").map(PathBuf::from), data_dir: Some(paths::mirai_dir()) };
    let found = node::find(Runtime::Node, &search)?;
    let user_data = paths::mirai_dir().join("exthost").join("user-data");
    std::fs::create_dir_all(&user_data).map_err(|error| format!("could not create {}: {error}", user_data.display()))?;
    Ok(Config {
        runtime: Runtime::Node,
        executable: found.executable,
        app_root,
        user_data,
        folders,
        extensions,
        settings: Map::new(),
        version: VSCODE_API_VERSION.to_string(),
        startup_events: vec!["*".to_string(), "onStartupFinished".to_string()],
        ui_sink: None,
    })
}
