//! Runs installed Zed extensions (WASM components) to get their language server commands.

mod api_v0_1;
mod api_v0_6;
mod download;
mod github_release;
mod host_calls;
mod host_state;
mod http;
mod loader;
mod lsp_command;
mod server_manifest;

pub use loader::{ApiVersion, api_version_for, extensions_root, language_server_command, preload_extension, run_in_root, work_dir_for};
pub use lsp_command::LspCommand;
pub use server_manifest::{ServerEntry, find_server_for_language, installed_server_entries, parse_server_entries};
