//! The project outline sent with a thread's first message, so the agent skips its first round of searching.

use std::path::PathBuf;
use std::time::Duration;

const SCAN_WAIT: Duration = Duration::from_millis(300);

pub(crate) struct OutlineRequest {
    root: PathBuf,
    budget_tokens: usize,
}

pub(crate) fn request_for(cwd: &str) -> Option<OutlineRequest> {
    if !agent::context_prefs::repo_map_enabled() {
        return None;
    }
    let root = PathBuf::from(cwd);
    root.is_dir().then(|| OutlineRequest { root, budget_tokens: agent::context_prefs::repo_map_budget() as usize })
}

/// Scans on a blocking thread. A scan that takes longer than the wait is left to finish (it fills the cache for next time).
pub(crate) async fn block_for(request: OutlineRequest) -> String {
    let OutlineRequest { root, budget_tokens } = request;
    let scan = tokio::task::spawn_blocking(move || context::RepoMap::load_or_scan(&root).render(budget_tokens));
    match tokio::time::timeout(SCAN_WAIT, scan).await {
        Ok(Ok(outline)) => frame(&outline),
        _ => String::new(),
    }
}

pub(crate) fn frame(outline: &str) -> String {
    if outline.trim().is_empty() {
        return String::new();
    }
    format!("Project outline (Mirai repo map). Outline only; read files before editing them.\n{}\n\n---\n\n", outline.trim_end())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_outline_adds_nothing() {
        assert_eq!(frame("  \n"), "");
    }

    #[test]
    fn outline_gets_a_title_and_a_divider() {
        let block = frame("src/a.rs\n  fn run() :1\n");
        assert!(block.starts_with("Project outline (Mirai repo map). Outline only; read files before editing them.\nsrc/a.rs"));
        assert!(block.ends_with("---\n\n"));
    }
}
