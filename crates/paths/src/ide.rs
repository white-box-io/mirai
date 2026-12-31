//! What a Claude Code CLI needs to find Mirai as its editor.
//!
//! The Claude Code extension in Mirai's extension host writes `~/.claude/ide/<port>.lock` with the host's workspace
//! folders. A `claude` picks the editor whose folders hold its working folder, so an agent or a terminal working in
//! another project than the one on screen found no Mirai and opened files in a running VS Code instead.
//! So terminals and agent sessions note the folder they work in here, and the window adds those projects to the
//! extension host's folders (`workspace::extension_glue`). This crate sits below all three, which is why it lives here.

use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// The variable the extension gives terminals; agents get it too (`agent_env`).
pub const SSE_PORT: &str = "CLAUDE_CODE_SSE_PORT";

/// Folders kept at most: each becomes a workspace folder that extensions (PHP, ESLint) may index.
const MOST_FOLDERS: usize = 6;

struct State {
    /// Newest first.
    folders: Vec<PathBuf>,
    /// Bumped on every change, so a caller can skip work when nothing moved.
    version: u64,
    port: Option<String>,
}

static STATE: Mutex<State> = Mutex::new(State { folders: Vec::new(), version: 0, port: None });

fn key(path: &Path) -> String {
    path.to_string_lossy().replace('/', "\\").trim_end_matches('\\').to_lowercase()
}

/// A terminal or an agent session works in `folder`: it moves to the front.
pub fn note_folder(folder: impl AsRef<Path>) {
    let folder = folder.as_ref();
    if folder.as_os_str().is_empty() {
        return;
    }
    let Ok(mut state) = STATE.lock() else { return };
    let wanted = key(folder);
    if state.folders.first().is_some_and(|first| key(first) == wanted) {
        return;
    }
    state.folders.retain(|known| key(known) != wanted);
    state.folders.insert(0, folder.to_path_buf());
    state.folders.truncate(MOST_FOLDERS);
    state.version += 1;
}

/// (version, folders newest first). The version changes whenever the list does.
pub fn noted_folders() -> (u64, Vec<PathBuf>) {
    STATE.lock().map(|state| (state.version, state.folders.clone())).unwrap_or_default()
}

/// The port the Claude Code extension in Mirai serves on; `None` clears it.
pub fn set_sse_port(port: Option<String>) {
    if let Ok(mut state) = STATE.lock() {
        state.port = port.filter(|port| !port.trim().is_empty());
    }
}

/// Variables for an agent process, so a Claude it runs connects to Mirai and not another editor.
pub fn agent_env() -> Vec<(String, String)> {
    STATE.lock().ok().and_then(|state| state.port.clone()).map(|port| vec![(SSE_PORT.to_string(), port)]).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folders_are_newest_first_without_repeats() {
        let base = noted_folders().0;
        note_folder(r"F:\work\shop");
        note_folder(r"F:\work\crm");
        note_folder(r"f:/work/shop/");
        let (version, folders) = noted_folders();
        assert_eq!(folders[0], PathBuf::from(r"f:/work/shop/"));
        assert_eq!(folders.iter().filter(|folder| key(folder) == key(Path::new(r"F:\work\shop"))).count(), 1);
        assert!(version > base);
        note_folder(r"f:/work/shop/");
        assert_eq!(noted_folders().0, version);
    }
}
