//! Helpers for running many workers well: file ownership, checks after a turn,
//! prompt templates, thread export and desktop notifications. Plain functions, no app state.

use std::path::{Path, PathBuf};

use crate::thread::{ChatItem, Thread};

// ---------- file ownership ----------

/// Files the thread touched that are not in its owned list. Owned entries may be files
/// or folders, absolute or relative to the project. Empty list = no rule.
pub fn files_outside_owned(touched: &[String], owned: &[String], project_folder: &str) -> Vec<String> {
    if owned.is_empty() {
        return Vec::new();
    }
    let owned_full: Vec<String> = owned.iter().map(|entry| full_path(entry, project_folder)).collect();
    let project_root = comparable(project_folder);
    touched
        .iter()
        .filter(|path| {
            let path = comparable(path);
            path != project_root && !owned_full.iter().any(|owned_path| path == *owned_path || path.starts_with(&format!("{owned_path}\\")))
        })
        .cloned()
        .collect()
}

fn full_path(entry: &str, project_folder: &str) -> String {
    let entry = entry.replace('/', "\\");
    let is_absolute = entry.as_bytes().get(1) == Some(&b':') || entry.starts_with("\\\\");
    let joined = if is_absolute { entry } else { format!("{}\\{}", project_folder.trim_end_matches(['\\', '/']), entry.trim_start_matches(".\\")) };
    comparable(&joined)
}

fn comparable(path: &str) -> String {
    path.replace('/', "\\").trim_end_matches('\\').to_lowercase()
}

// ---------- checks after a turn ----------

#[cfg(windows)]
pub fn hide_window(command: &mut std::process::Command) {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    command.creation_flags(CREATE_NO_WINDOW);
}

#[cfg(not(windows))]
pub fn hide_window(_: &mut std::process::Command) {}

// ---------- prompt templates ----------

fn templates_folder() -> PathBuf {
    paths::templates_dir()
}

const DEFAULT_WORKER_TEMPLATE: &str = "Rules: Do NOT use SSH or any server. Skip any VS Code profile check; do not ask questions.
Ignore the PSReadLine warning. Max 15 file reads, then answer. Give a short progress note per file.
Only touch the files named in the task. Answer every section before stopping.
End with: files changed, how you checked them.";

const DEFAULT_TEMPLATES: [(&str, &str); 4] = [
    ("worker", DEFAULT_WORKER_TEMPLATE),
    ("bug-fix", "Find the real cause first and name it with evidence. Fix the cause, not the symptom.\nKeep the change small. Say how you proved it works."),
    ("review", "Review only, do not edit files. List real bugs first, most severe first, each with file:line and a one-line fix.\nSkip style nits."),
    ("explain", "Explain how this works in short plain sentences. Name the files and functions involved. Do not edit anything."),
];

/// Template names (file names without .md). Makes the default templates on first use.
pub fn template_names() -> Vec<String> {
    let folder = templates_folder();
    if !folder.is_dir() {
        let _ = std::fs::create_dir_all(&folder);
        for (name, text) in DEFAULT_TEMPLATES {
            let _ = std::fs::write(folder.join(format!("{name}.md")), text);
        }
    }
    let mut names: Vec<String> = std::fs::read_dir(&folder)
        .map(|entries| {
            entries
                .flatten()
                .filter_map(|entry| entry.file_name().to_string_lossy().strip_suffix(".md").map(String::from))
                .collect()
        })
        .unwrap_or_default();
    names.sort();
    names
}

pub fn template_text(name: &str) -> Option<String> {
    let safe = !name.is_empty() && name.chars().all(|character| character.is_ascii_alphanumeric() || character == '-' || character == '_');
    if !safe {
        return None;
    }
    template_names();
    std::fs::read_to_string(templates_folder().join(format!("{name}.md"))).ok()
}

/// Template rules go after the task (and after any #brain tags on its first line).
pub fn prompt_with_template(prompt: &str, template: &str) -> String {
    format!("{}\n\n{}", prompt.trim_end(), template.trim())
}

// ---------- export ----------

/// Writes the thread as markdown to `<folder>/_Memory/threads/<date>-<slug>.md`; returns the path.
pub fn export_thread(thread: &Thread, agent_id: &str, folder: Option<&str>) -> std::io::Result<PathBuf> {
    let base = folder.unwrap_or(&thread.cwd);
    let target_folder = Path::new(base).join("_Memory").join("threads");
    std::fs::create_dir_all(&target_folder)?;
    let date = crate::settings::now_iso_utc().chars().take(10).collect::<String>();
    let path = target_folder.join(format!("{date}-{}-{}.md", slug(&thread.title), thread.id));
    std::fs::write(&path, thread_markdown(thread, agent_id, &date))?;
    Ok(path)
}

fn slug(title: &str) -> String {
    let lowered: String = title.to_lowercase().chars().map(|character| if character.is_ascii_alphanumeric() { character } else { '-' }).collect();
    let words: Vec<&str> = lowered.split('-').filter(|word| !word.is_empty()).collect();
    let joined = words.join("-");
    if joined.is_empty() { "thread".into() } else { joined.chars().take(40).collect() }
}

fn thread_markdown(thread: &Thread, agent_id: &str, date: &str) -> String {
    let mut text = format!("# {}\n\n- Date: {date}\n- Agent: {agent_id}\n- Folder: {}\n- Turns: {}\n", thread.title, thread.cwd, thread.turns);
    if !thread.files_touched.is_empty() {
        text.push_str("- Files:\n");
        for file in &thread.files_touched {
            text.push_str(&format!("  - `{file}`\n"));
        }
    }
    for item in &thread.items {
        match item {
            ChatItem::User(prompt) => text.push_str(&format!("\n## You\n\n{prompt}\n")),
            ChatItem::Agent(reply) => text.push_str(&format!("\n## Agent\n\n{reply}\n")),
            ChatItem::Tool { title, kind, status, .. } => text.push_str(&format!("- `{kind}` {} ({status})\n", title.lines().next().unwrap_or_default())),
            ChatItem::Note(note) => text.push_str(&format!("> {note}\n")),
            ChatItem::Error(error) => text.push_str(&format!("\n**Error:** {error}\n")),
            ChatItem::Compacted(summary) => text.push_str(&format!("\n## Compacted summary\n\n{summary}\n")),
            ChatItem::Plan(plan) => text.push_str(&format!("\n## Plan\n\n{plan}\n")),
            ChatItem::Cached { text: answer, .. } => text.push_str(&format!("\n## Agent (cached answer)\n\n{answer}\n")),
            ChatItem::Checks { results, skipped } => text.push_str(&format!("> {}\n", checks_line_text(results, skipped))),
            ChatItem::Thought(_) => {}
        }
    }
    text
}

/// "Checks: php lint passed / cargo check failed", for exports.
pub fn checks_line_text(results: &[(String, bool)], skipped: &[String]) -> String {
    let mut parts: Vec<String> = results.iter().map(|(name, passed)| format!("{name} {}", if *passed { "passed" } else { "failed" })).collect();
    parts.extend(skipped.iter().map(|note| format!("skipped: {note}")));
    format!("Checks: {}", parts.join(" / "))
}

// ---------- desktop notification ----------

/// A Windows tray balloon (WinRT toasts from the PowerShell app id do not show on this machine).
/// Fire and forget; failure is silent.
pub fn notify(title: &str, body: &str) {
    let clean = |text: &str| text.replace(['\'', '"', '<', '>', '&', '`', '$'], " ").chars().take(180).collect::<String>();
    let script = format!(
        "Add-Type -AssemblyName System.Windows.Forms; Add-Type -AssemblyName System.Drawing;\
         $notifyIcon = New-Object System.Windows.Forms.NotifyIcon;\
         $notifyIcon.Icon = [System.Drawing.SystemIcons]::Information;\
         $notifyIcon.BalloonTipTitle = '{}'; $notifyIcon.BalloonTipText = '{}';\
         $notifyIcon.Visible = $true; $notifyIcon.ShowBalloonTip(6000);\
         Start-Sleep -Seconds 7; $notifyIcon.Dispose()",
        clean(title),
        clean(body)
    );
    let mut command = std::process::Command::new("powershell.exe");
    command.args(["-NoProfile", "-NonInteractive", "-Command", &script]);
    command.stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null());
    hide_window(&mut command);
    let _ = command.spawn();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn owned_files_and_folders_are_respected() {
        let touched = vec![r"F:\todo\index.html".to_string(), r"F:\todo\css\base.css".to_string(), r"F:\todo\js\app.js".to_string()];
        let owned = vec!["index.html".to_string(), "css/".to_string()];
        assert_eq!(files_outside_owned(&touched, &owned, r"F:\todo"), vec![r"F:\todo\js\app.js".to_string()]);
        assert!(files_outside_owned(&touched, &[], r"F:\todo").is_empty());
    }

    #[test]
    fn slug_is_safe_for_file_names() {
        assert_eq!(slug("create ONLY `index.html`!"), "create-only-index-html");
        assert_eq!(slug("***"), "thread");
    }
}
