//! Compiles an installed extension once and runs its `language-server-command` export.

use crate::host_state::HostState;
use crate::lsp_command::LspCommand;
use crate::server_manifest::parse_server_entries;
use anyhow::{Context, Result, bail};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex, OnceLock};
use wasmtime::component::Component;
use wasmtime::{Config, Engine, OptLevel};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ApiVersion {
    V0_1,
    V0_6,
}

/// Maps the `lib.version` of `extension.toml` to the WIT we have. Zed's 0.7 API still uses the 0.6 WIT.
pub fn api_version_for(lib_version: &str) -> Result<ApiVersion> {
    let mut parts = lib_version.split('.').map(|part| part.parse::<u32>().unwrap_or(0));
    let (major, minor) = (parts.next().unwrap_or(0), parts.next().unwrap_or(0));
    match (major, minor) {
        (0, 1) => Ok(ApiVersion::V0_1),
        (0, 6..) => Ok(ApiVersion::V0_6),
        _ => bail!("extension API {lib_version} is not supported (supported: 0.1, 0.6, 0.7)"),
    }
}

struct LoadedExtension {
    component: Component,
    api: ApiVersion,
}

static ENGINE: OnceLock<Engine> = OnceLock::new();
static LOADED: LazyLock<Mutex<HashMap<String, Arc<LoadedExtension>>>> = LazyLock::new(|| Mutex::new(HashMap::new()));

pub fn extensions_root() -> Option<PathBuf> {
    let home = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME"))?;
    Some(PathBuf::from(home).join(".mirai").join("extensions"))
}

pub fn work_dir_for(extensions_root: &Path, extension_id: &str) -> PathBuf {
    extensions_root.join("work").join(extension_id)
}

/// Asks the extension how to start `language_server_id`. May download the server; call off the UI thread.
pub fn language_server_command(extension_id: &str, language_server_id: &str, language_name: &str, worktree_root: &Path) -> Result<LspCommand> {
    let root = extensions_root().context("no home folder")?;
    run_in_root(&root, extension_id, language_server_id, worktree_root).with_context(|| format!("{extension_id}: starting {language_server_id} for {language_name}"))
}

/// Compiles the extension's wasm now so the first server start is faster.
pub fn preload_extension(extension_id: &str) -> Result<()> {
    let root = extensions_root().context("no home folder")?;
    load_extension(&root, extension_id).map(|_| ())
}

pub fn run_in_root(extensions_root: &Path, extension_id: &str, language_server_id: &str, worktree_root: &Path) -> Result<LspCommand> {
    let loaded = load_extension(extensions_root, extension_id)?;
    let work_dir = work_dir_for(extensions_root, extension_id);
    let state = HostState::new(&work_dir, worktree_root)?;
    let engine = shared_engine()?;
    match loaded.api {
        ApiVersion::V0_6 => crate::api_v0_6::language_server_command(engine, &loaded.component, state, language_server_id),
        ApiVersion::V0_1 => crate::api_v0_1::language_server_command(engine, &loaded.component, state, language_server_id),
    }
}

fn load_extension(extensions_root: &Path, extension_id: &str) -> Result<Arc<LoadedExtension>> {
    let mut loaded = LOADED.lock().map_err(|_| anyhow::anyhow!("extension cache is poisoned"))?;
    if let Some(existing) = loaded.get(extension_id) {
        return Ok(existing.clone());
    }
    let folder = extensions_root.join(extension_id);
    let api = read_api_version(&folder)?;
    let component = Component::from_file(shared_engine()?, folder.join("extension.wasm")).context("could not compile extension.wasm")?;
    let extension = Arc::new(LoadedExtension { component, api });
    loaded.insert(extension_id.to_string(), extension.clone());
    Ok(extension)
}

fn read_api_version(folder: &Path) -> Result<ApiVersion> {
    let text = std::fs::read_to_string(folder.join("extension.toml")).context("no extension.toml")?;
    let version = parse_server_entries(&text).into_iter().find_map(|entry| entry.api_version).context("extension has no Rust lib version")?;
    api_version_for(&version)
}

fn shared_engine() -> Result<&'static Engine> {
    if let Some(engine) = ENGINE.get() {
        return Ok(engine);
    }
    let mut config = Config::new();
    config.wasm_component_model(true);
    config.cranelift_opt_level(OptLevel::None);
    let engine = Engine::new(&config)?;
    Ok(ENGINE.get_or_init(|| engine))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn picks_the_wit_for_each_api_version() {
        assert_eq!(api_version_for("0.1.0").unwrap(), ApiVersion::V0_1);
        assert_eq!(api_version_for("0.6.0").unwrap(), ApiVersion::V0_6);
        assert_eq!(api_version_for("0.7.0").unwrap(), ApiVersion::V0_6);
        assert!(api_version_for("0.3.0").is_err());
        assert!(api_version_for("1.0.0").is_err());
    }

    #[::core::prelude::v1::test]
    fn work_folders_are_per_extension() {
        assert_eq!(work_dir_for(Path::new("C:/e"), "zig"), Path::new("C:/e/work/zig"));
    }
}
