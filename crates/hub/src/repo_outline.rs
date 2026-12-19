//! The project overview sent with a thread's first message, so the agent skips its first round of searching.
//! A git project gets its brain pack (packages, hot files, notes, how to ask the brain); any other folder,
//! or a brain still on its very first scan, gets the plain repo map outline.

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

/// Waits up to a moment for the brain, then for the outline. A scan that takes longer is left to finish
/// on its blocking thread, so the next thread in this project gets it.
pub(crate) async fn block_for(request: OutlineRequest) -> String {
    let OutlineRequest { root, budget_tokens } = request;
    if agent::context_prefs::brain_enabled()
        && let Some(project) = project_brain::feed::brain_root(&root)
    {
        let pack = tokio::task::spawn_blocking(move || {
            let brain = project_brain::shared(&project).ok()?;
            let brain = brain.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
            brain.overview(budget_tokens).ok()
        });
        if let Ok(Ok(Some(pack))) = tokio::time::timeout(SCAN_WAIT, pack).await {
            if !pack.trim().is_empty() {
                return frame_brain(&pack);
            }
        }
    }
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

pub(crate) fn frame_brain(pack: &str) -> String {
    format!(
        "Project brain pack (Mirai). This is your map of the project and the brain_overview answer: start from it instead of searching, and ask the mirai-brain tools only for what it lacks.\n{}\n\n---\n\n",
        pack.trim_end()
    )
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

    #[test]
    fn brain_pack_gets_a_title_and_a_divider() {
        let block = frame_brain("Packages\n- crates/app\n");
        assert!(block.starts_with("Project brain pack (Mirai)."));
        assert!(block.contains("- crates/app") && block.ends_with("---\n\n"));
    }
}
