//! Connectors and project links (no secrets in either file).
//! - `~/.mirai/connectors.json`: servers you can reach: name, host, port, user, SSH key. As many as you need.
//! - `~/.mirai/project_links.json`: each project's link to one connector: remote root, backup folder, database.
//! The office code works on a resolved `Connection` (link + its connector) for one project.
//! `import_from_vscode` fills both from `.vscode/remote-dir-diff.json` and `.vscode/sftp.json`; a password found
//! there goes to the encrypted secrets.db, never to these files.

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

mod types;
pub use types::*;
mod storage;
pub use storage::*;
mod links;
pub use links::*;
mod vscode_import;
pub use vscode_import::*;
#[cfg(test)]
mod tests;
