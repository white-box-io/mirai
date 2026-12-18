//! A small language server client over stdio: start a server, sync documents, ask for completion, hover and
//! definition, and read the diagnostics it publishes.

mod client;
mod framing;
mod job;
mod lock;
mod manager;
mod servers;
mod uri;
mod workspace_symbols;

pub use client::{LspClient, hint_text};
pub use workspace_symbols::WorkspaceSymbolHit;
pub use framing::{encode_message, read_message};
pub use manager::{Attached, IDLE_LIMIT, LspManager, ServerInfo, should_stop};
pub use servers::{Language, ServerCandidate, find_on_path, language_for_extension, language_id_for_extension, languages, pick_server};
pub use uri::{normalize_path, path_to_uri, uri_to_path};
