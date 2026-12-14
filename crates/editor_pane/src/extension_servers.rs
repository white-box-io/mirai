//! Language servers offered by installed Zed extensions, run through `extension_host`.

use lsp_client::{ExtensionCommand, ExtensionServerChoice, ExtensionServerSource, LspManager};
use std::path::Path;
use std::sync::Arc;

pub fn lsp_manager_with_extensions() -> LspManager {
    let mut manager = LspManager::new();
    manager.set_extension_source(Arc::new(InstalledExtensionServers));
    manager
}

pub struct InstalledExtensionServers;

impl ExtensionServerSource for InstalledExtensionServers {
    fn choose(&self, path: &Path) -> Option<ExtensionServerChoice> {
        let language_name = extension_languages::language_name_for_path(path)?;
        let entries = extension_host::installed_server_entries(&extension_host::extensions_root()?);
        let entry = extension_host::find_server_for_language(&entries, &language_name)?;
        Some(ExtensionServerChoice { extension_id: entry.extension_id, language_name, server_id: entry.language_server_id })
    }

    fn command(&self, choice: &ExtensionServerChoice, project_root: &Path) -> Result<ExtensionCommand, String> {
        let extensions_root = extension_host::extensions_root().ok_or("no home folder")?;
        let command = extension_host::language_server_command(&choice.extension_id, &choice.server_id, &choice.language_name, project_root).map_err(|error| format!("{error:#}"))?;
        let work_dir = extension_host::work_dir_for(&extensions_root, &choice.extension_id);
        Ok(ExtensionCommand { program: command.program_path(&work_dir), args: command.args })
    }
}
