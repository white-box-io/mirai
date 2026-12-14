//! Leader sessions as another Windows user (Antigravity accounts): the terminal runs `mirai-pty outer`,
//! which starts `mirai-pty inner` as that user with its own ConPTY. mirai-pty is carried inside mirai.exe and
//! written to `C:\Users\Public\Mirai`, where the account users can run it.

use anyhow::{Context as _, Result};
use serde_json::Value;
use std::path::PathBuf;

const MIRAI_PTY: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/mirai-pty.exe"));

fn shared_folder() -> PathBuf {
    let public = std::env::var("PUBLIC").unwrap_or_else(|_| "C:/Users/Public".into());
    PathBuf::from(public).join("Mirai")
}

/// FNV-1a, so each build of mirai-pty gets its own file name and a running copy is never overwritten.
fn content_hash(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325u64, |hash, byte| (hash ^ u64::from(*byte)).wrapping_mul(0x0100_0000_01b3))
}

/// Path of mirai-pty.exe, written there the first time this build needs it.
pub fn mirai_pty_path() -> Result<PathBuf> {
    let folder = shared_folder();
    std::fs::create_dir_all(&folder).with_context(|| format!("create {}", folder.display()))?;
    let path = folder.join(format!("mirai-pty-{:016x}.exe", content_hash(MIRAI_PTY)));
    if !path.exists() {
        let temporary = path.with_extension("tmp");
        std::fs::write(&temporary, MIRAI_PTY).context("write mirai-pty.exe")?;
        std::fs::rename(&temporary, &path).context("place mirai-pty.exe")?;
    }
    Ok(path)
}

/// Hands MCP servers to the other user's side; it merges them into its own config and deletes the file.
pub fn write_mcp_handover(session_number: usize, servers: Value) -> Result<PathBuf> {
    let path = shared_folder().join(format!("leader-mcp-{session_number}.json"));
    std::fs::write(&path, serde_json::to_string(&serde_json::json!({ "mcpServers": servers }))?)?;
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn hash_changes_with_content() {
        assert_ne!(content_hash(b"a"), content_hash(b"b"));
        assert!(!MIRAI_PTY.is_empty());
    }
}
