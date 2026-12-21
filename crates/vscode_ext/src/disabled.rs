//! Disabled extensions stay installed but load nothing: their ids are kept in
//! `~/.mirai/vscode-extensions/.disabled.json`.

use std::path::PathBuf;

use crate::install::vscode_extensions_root;

fn file() -> Option<PathBuf> {
    Some(vscode_extensions_root()?.join(".disabled.json"))
}

/// The lowercase ids of the disabled extensions.
pub fn disabled_ids() -> Vec<String> {
    let Some(file) = file() else { return Vec::new() };
    let Ok(text) = std::fs::read_to_string(file) else { return Vec::new() };
    serde_json::from_str::<Vec<String>>(&text).unwrap_or_default().into_iter().map(|id| id.to_lowercase()).collect()
}

pub fn is_disabled(id: &str) -> bool {
    disabled_ids().contains(&id.to_lowercase())
}

/// Disables or enables `id`.
pub fn set_disabled(id: &str, disabled: bool) -> anyhow::Result<()> {
    let file = file().ok_or_else(|| anyhow::anyhow!("could not find your home folder"))?;
    let mut ids = disabled_ids();
    ids.retain(|existing| *existing != id.to_lowercase());
    if disabled {
        ids.push(id.to_lowercase());
    }
    if let Some(parent) = file.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(file, serde_json::to_vec_pretty(&ids)?)?;
    Ok(())
}
