//! Starts a GitHub issue in its own worktree and agent thread.

use std::path::{Path, PathBuf};

use git_panel::git_assist;
use hub::{HubCall, HubHandle, ProjectCall};

/// Adds `<project>/../<name>-wt-<branch>` on a new branch off the default base branch.
/// Blocking: run it on the background executor.
pub(crate) fn create_issue_worktree(project_root: &Path, branch: &str) -> Result<PathBuf, String> {
    let base = git_assist::default_base_branch(project_root);
    let parent = project_root.parent().ok_or("the project has no parent folder")?;
    let name = project_root.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
    let folder = parent.join(format!("{name}-wt-{}", branch.replace(['/', '\\'], "-")));
    let folder_text = folder.to_string_lossy().into_owned();
    let mut command = std::process::Command::new("git");
    command.current_dir(project_root).args(["worktree", "add", "-b", branch, folder_text.as_str(), base.as_str()]);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt as _;
        command.creation_flags(0x0800_0000);
    }
    let output = command.output().map_err(|error| format!("could not start git: {error}"))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        return Err(if stderr.is_empty() { String::from_utf8_lossy(&output.stdout).trim().to_string() } else { stderr });
    }
    let _ = git_panel::record_worktree_base(project_root, branch, &base);
    Ok(folder)
}

/// Registers the worktree folder as a project, opens a thread there and sends it the issue.
/// Returns the folder (in the hub's form) and the new thread id.
pub(crate) async fn start_issue_thread(hub: HubHandle, folder: &Path, agent_id: Option<String>, prompt: String) -> Result<(String, String), String> {
    let folder = hub::windows_folder(&folder.to_string_lossy());
    let project = hub.call(HubCall::Project(ProjectCall::Create { folder: folder.clone() })).await.map_err(|error| error.to_string())?;
    error_of(&project)?;
    let answer = hub.call(HubCall::NewThread { agent_id, cwd: Some(folder.clone()) }).await.map_err(|error| error.to_string())?;
    error_of(&answer)?;
    let thread_id = answer.get("threadId").and_then(|value| value.as_str()).ok_or("Mirai did not return a thread id")?.to_string();
    let sent = hub.call(HubCall::SendMessage { thread_id: thread_id.clone(), prompt }).await.map_err(|error| error.to_string())?;
    error_of(&sent)?;
    Ok((folder, thread_id))
}

fn error_of(answer: &serde_json::Value) -> Result<(), String> {
    match answer.get("error").and_then(|value| value.as_str()) {
        Some(error) => Err(error.to_string()),
        None => Ok(()),
    }
}
