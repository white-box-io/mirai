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

/// Extension `id` and every extension it depends on (`extensionDependencies`), out of `all`.
fn with_dependencies(all: Vec<ScannedExtension>, id: &str) -> Vec<ScannedExtension> {
    let mut wanted = vec![id.to_lowercase()];
    let mut next = 0;
    while let Some(current) = wanted.get(next).cloned() {
        next += 1;
        let Some(extension) = all.iter().find(|extension| extension.id.eq_ignore_ascii_case(&current)) else { continue };
        for dependency in extension.description["extensionDependencies"].as_array().into_iter().flatten().filter_map(|id| id.as_str()) {
            let dependency = dependency.to_lowercase();
            if !wanted.contains(&dependency) {
                wanted.push(dependency);
            }
        }
    }
    all.into_iter().filter(|extension| wanted.contains(&extension.id.to_lowercase())).collect()
}

/// Blocking disk and process work; call it off the UI thread. `Err` says why the host stays off.
/// `only` names the one extension an extension tab runs (with what it depends on); `None` runs them all.
pub fn prepare(folders: Vec<PathBuf>, only: Option<&str>) -> Result<Config, String> {
    let app_root = bundle_folder();
    let entry = app_root.join("out-exthost").join("bootstrap-exthost.js");
    if !entry.is_file() {
        return Err(format!("no extension host bundle at {}", entry.display()));
    }
    // Folders an uninstall couldn't delete while their programs ran go before anything loads.
    vscode_ext::finish_pending_removals();
    let mut extensions = scan_installed();
    if let Some(id) = only {
        extensions = with_dependencies(extensions, id);
    }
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

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use serde_json::json;

    use super::*;

    #[test]
    fn a_tab_runs_its_extension_and_what_it_needs() {
        let extension = |id: &str, needs: &[&str]| ScannedExtension { id: id.into(), location: PathBuf::from("."), description: Arc::new(json!({ "extensionDependencies": needs })) };
        let all = vec![extension("Pub.Chat", &["pub.base"]), extension("pub.Base", &["pub.chat"]), extension("pub.other", &[])];
        let ids: Vec<String> = with_dependencies(all, "pub.chat").into_iter().map(|extension| extension.id).collect();
        assert_eq!(ids, ["Pub.Chat", "pub.Base"]);
    }
}
