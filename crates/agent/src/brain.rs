//! Rules and brain notes, the same for every thread:
//! a message starting with `#brain:ui|code|both` and/or `#recipe:<name>` gets the shared notes
//! from `~/.mirai/brain/` in front of it, and the global and project rules go into its first turn.
//! Projects and their rules live in `~/.mirai/projects.json` (filled once by the T3 import).

const UI_FILES: [&str; 3] = ["ui/rules.md", "ui/mistakes.md", "ui/skills/landing-page-design/SKILL.md"];
const CODE_FILES: [&str; 2] = ["code/rules.md", "code/mistakes.md"];

/// A saved project: name, folder, worker rules, and files pinned to every new session.
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct Project {
    pub title: String,
    pub folder: String,
    #[serde(default)]
    pub worker_rules: String,
    /// Paths relative to the project folder, attached to the first turn of each session.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pinned_files: Vec<String>,
    /// Old single check command. Read once to move it into the project's check list; never written back.
    #[serde(default, skip_serializing)]
    pub check_command: String,
}

fn project_holding<'a>(projects: &'a [Project], folder: &str) -> Option<&'a Project> {
    let wanted = normalize(folder);
    projects.iter().filter(|project| !project.folder.is_empty() && wanted.starts_with(&normalize(&project.folder))).max_by_key(|project| project.folder.len())
}

/// Full paths of the pinned files of the project holding `folder`.
pub fn pinned_files_for_folder(projects: &[Project], folder: &str) -> Vec<String> {
    let Some(project) = project_holding(projects, folder) else { return Vec::new() };
    project.pinned_files.iter().map(|file| std::path::Path::new(&project.folder).join(file).to_string_lossy().into_owned()).collect()
}

/// Pinned files as `@"path"` mentions, so the attachment finder picks them up.
pub fn pinned_mentions(files: &[String]) -> String {
    files.iter().map(|file| format!(" @\"{file}\"")).collect()
}

/// Saved projects. Empty if the file is missing.
pub fn saved_projects() -> Vec<Project> {
    let mut projects: Vec<Project> = std::fs::read_to_string(paths::projects_file()).ok().and_then(|text| serde_json::from_str(&text).ok()).unwrap_or_default();
    if move_old_check_commands(&mut projects) {
        let _ = save_projects(&projects);
    }
    projects
}

/// One-time move of each old `check_command` into the project's check list (`ProjectLink.checks`).
/// A command is cleared only after its link is saved. True when something moved (the file is then rewritten without the field).
fn move_old_check_commands(projects: &mut [Project]) -> bool {
    let mut moved = false;
    for project in projects.iter_mut().filter(|project| !project.check_command.trim().is_empty() && !project.folder.is_empty()) {
        let mut link = office::connection::link_for_project(&project.folder).unwrap_or_else(|| office::ProjectLink {
            local_root: project.folder.clone(),
            name: project.title.clone(),
            auto_backup: true,
            ..Default::default()
        });
        office::checks::add_single_command(&mut link.checks, &project.check_command);
        if office::connection::save_link(&link).is_ok() {
            project.check_command.clear();
            moved = true;
        }
    }
    moved
}

pub fn save_projects(projects: &[Project]) -> anyhow::Result<()> {
    let path = paths::projects_file();
    std::fs::create_dir_all(paths::mirai_dir())?;
    let temporary = path.with_extension("json.tmp");
    std::fs::write(&temporary, serde_json::to_vec_pretty(projects)?)?;
    std::fs::rename(temporary, path)?;
    Ok(())
}

/// Worker rules of the project whose folder holds `folder` (longest match wins).
pub fn rules_for_folder(projects: &[Project], folder: &str) -> String {
    project_holding(projects, folder).map(|project| project.worker_rules.clone()).unwrap_or_default()
}

const DEFAULT_RULES: &str = "\
- Do NOT use SSH or touch any server, even read-only. Ask the user or the thread that started you first.
- Change only the files the task names. Ask the user or the thread that started you before touching anything else.
- Never print or save passwords, keys or tokens.
- Keep code simple: small plain functions, descriptive names, few comments.
- Answer every section of the task before stopping; say plainly what you could not check.

# Project memory
Every project keeps its docs in `_Memory/`:
- `handoff.md`: read it first. Current state and the next step.
- `session/`: one file per session, `<YYYY-MM-DD-HHMM>-<name>.md`. Read the newest one next; update it as each task finishes (goal, files touched, verified, open, next).
- `decisions.md`: design choices and why, newest at the bottom.
- `design/`, `research/`: references.
Rewrite `handoff.md` before a session you started yourself ends.
";

/// Older default rules said "the leader" and described the lessons and playbooks Mirai no longer keeps.
const OLD_SERVER_LINES: &str = "\
- Do NOT use SSH or touch any server, even read-only. Only the leader does that, after asking.
- Change only the files the task names. Ask the leader before touching anything else.
";

const NEW_SERVER_LINES: &str = "\
- Do NOT use SSH or touch any server, even read-only. Ask the user or the thread that started you first.
- Change only the files the task names. Ask the user or the thread that started you before touching anything else.
";

const OLD_MEMORY_SECTION: &str = "\
# Memory
Each project keeps its memory in `_Memory/`, managed with the mirai_memory tools:
- Rules (this file and the project's rules) and Lessons come with every session.
- Playbooks come only with matching tasks: `#brain:ui` gets `_Memory/design.md`, `#brain:code` or `#brain:test` gets `_Memory/testing.md`. Each stays under 2k tokens.
- Knowledge (`handoff.md`, `decisions.md`, `notes.md`, `log.md`) is never sent; read it with memory_search or memory_read.
- Workers: save a project fact with memory_add, a mistake worth remembering with lesson_add. Never change rules or playbooks.
- Leaders: read handoff.md first. After the user approves a design or a test way, add it with playbook_update (merge old lines when it is full).
  Keep handoff.md current with handoff_write; record choices with decision_add. Start worker tasks with the tag that picks their playbook.
";

/// The saved rules with the old default wording swapped for the new. Text the user wrote stays as it is.
fn upgraded_default_rules(saved: &str) -> String {
    let new_memory_section = DEFAULT_RULES.split_once("# Project memory").map(|(_, rest)| format!("# Project memory{rest}")).unwrap_or_default();
    saved.replace(OLD_SERVER_LINES, NEW_SERVER_LINES).replace(OLD_MEMORY_SECTION, &new_memory_section)
}

/// A fresh install gets sensible rules; Settings → Rules edits them. Rules saved by an older version
/// get the new wording where they still hold the old default text.
pub fn ensure_default_rules() {
    let path = paths::rules_file();
    if path.exists() {
        if let Ok(saved) = std::fs::read_to_string(&path) {
            let upgraded = upgraded_default_rules(&saved);
            if upgraded != saved {
                let _ = std::fs::write(&path, upgraded);
            }
        }
        return;
    }
    if let Some(folder) = path.parent() {
        let _ = std::fs::create_dir_all(folder);
    }
    let _ = std::fs::write(path, DEFAULT_RULES);
}

/// Rules for every worker, every session: `~/.mirai/rules.md`.
pub fn global_rules() -> String {
    std::fs::read_to_string(paths::rules_file()).map(|text| text.trim().to_string()).unwrap_or_default()
}

/// Project rules: the saved project's worker rules, else `<project>/_Memory/worker-rules.md`.
pub fn project_rules(projects: &[Project], project_folder: Option<&str>, cwd: &str) -> String {
    let saved_rules = rules_for_folder(projects, cwd);
    if !saved_rules.trim().is_empty() {
        return saved_rules;
    }
    let folder = project_folder.unwrap_or(cwd);
    std::fs::read_to_string(std::path::Path::new(folder).join("_Memory").join("worker-rules.md")).map(|text| text.trim().to_string()).unwrap_or_default()
}

/// Mirai's own rules for every agent, every provider, every project. Built in, so an edit of
/// `rules.md` can't lose them; Settings → Rules shows them under "Mirai".
pub const MIRAI_RULES: &str = "\
# Project brain (mirai-brain tools)
Mirai keeps a live map of this project. Use its tools to save steps, never to add them: each one should replace a search or a read you would otherwise do.
They are a shortcut, never a requirement. If they are not in your tool list, or one fails or lacks the answer, carry on with your own tools. Never stop, refuse or skip the task because of them.
- Your first message already holds the project overview. Call brain_overview only if it is missing.
- Ask in batches: each call costs you a step, so put everything you need in one call (queries, names, paths).
- To find where something is defined or done, use brain_find instead of grep, glob or listing folders, not before them. A name comes back with its code.
- For functions or types, brain_code gives just their bodies with line numbers instead of whole files.
- brain_file is worth it for a big or unfamiliar file, to pick the lines to read. Just read a small file.
- Before you change something other files use, brain_related lists them. brain_history shows who changed a file lately.
- Don't read the same lines twice in a task unless they changed.
- When you learn something the next agent will need (what a file is for, a trap), save it with brain_note in one line.";

/// Mirai's built-in rules, or nothing while the project brain is switched off in Settings.
fn mirai_rules() -> String {
    if crate::context_prefs::brain_enabled() { MIRAI_RULES.to_string() } else { String::new() }
}

/// Mirai's rules, then the global rules, then the project's, for a session's first turn.
pub fn session_rules(projects: &[Project], project_folder: Option<&str>, cwd: &str) -> String {
    [mirai_rules(), global_rules(), project_rules(projects, project_folder, cwd)].into_iter().filter(|rules| !rules.is_empty()).collect::<Vec<_>>().join("\n\n")
}

/// The same rules for a leader terminal (Claude, Codex, OpenCode and the rest) started in `folder`.
pub fn leader_rules(folder: Option<&str>) -> String {
    match folder.filter(|folder| !folder.is_empty()) {
        Some(folder) => session_rules(&saved_projects(), Some(folder), folder),
        None => [mirai_rules(), global_rules()].into_iter().filter(|rules| !rules.is_empty()).collect::<Vec<_>>().join("\n\n"),
    }
}

pub fn normalize(path: &str) -> String {
    path.replace('/', "\\").trim_end_matches('\\').to_lowercase()
}

/// The message with brain notes and project rules in front, or unchanged if neither applies.
pub fn with_brain_notes(message: &str, project_rules: &str) -> String {
    let (tags, task) = split_leading_tags(message);
    if tags.is_empty() && project_rules.is_empty() {
        return message.to_string();
    }
    let mut parts = vec!["Follow these rules and notes for this task:".to_string()];
    if !project_rules.is_empty() {
        parts.push(format!("<rules>\n{project_rules}\n</rules>"));
    }
    for relative_path in files_for_tags(&tags) {
        let content = std::fs::read_to_string(paths::brain_dir().join(&relative_path))
            .map(|content| content.trim().to_string())
            .unwrap_or_else(|_| "missing".into());
        parts.push(format!("<brain file=\"{relative_path}\">\n{content}\n</brain>"));
    }
    parts.push("Task:".into());
    parts.push(task.to_string());
    parts.join("\n\n")
}

/// Leading `#brain:x` / `#recipe:y` tags, and the rest of the message.
pub fn split_leading_tags(message: &str) -> (Vec<(String, String)>, &str) {
    let mut tags = Vec::new();
    let mut rest = message.trim_start();
    while let Some(tag_text) = rest.strip_prefix('#') {
        let end = tag_text.find(char::is_whitespace).unwrap_or(tag_text.len());
        let Some((kind, name)) = tag_text[..end].split_once(':') else { break };
        if !matches!(kind, "brain" | "recipe") || name.is_empty() {
            break;
        }
        tags.push((kind.to_string(), name.to_string()));
        rest = tag_text[end..].trim_start();
    }
    (tags, rest)
}

fn files_for_tags(tags: &[(String, String)]) -> Vec<String> {
    let mut files: Vec<String> = Vec::new();
    let mut add = |file: &str| {
        if !files.iter().any(|existing| existing == file) {
            files.push(file.to_string());
        }
    };
    for (kind, name) in tags {
        match (kind.as_str(), name.as_str()) {
            ("brain", "ui") => ["rules.md"].iter().chain(UI_FILES.iter()).for_each(|file| add(file)),
            ("brain", "code") => ["rules.md"].iter().chain(CODE_FILES.iter()).for_each(|file| add(file)),
            ("brain", "both") => ["rules.md"].iter().chain(UI_FILES.iter()).chain(CODE_FILES.iter()).for_each(|file| add(file)),
            ("recipe", recipe) => add(&format!("recipes/{recipe}.md")),
            _ => {}
        }
    }
    files
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn leading_tags_are_split_from_the_task() {
        let (tags, task) = split_leading_tags("#brain:code #recipe:fix-php  Fix the login page");
        assert_eq!(tags, vec![("brain".into(), "code".into()), ("recipe".into(), "fix-php".into())]);
        assert_eq!(task, "Fix the login page");
    }

    #[test]
    fn old_default_rules_get_the_new_wording_and_user_text_stays() {
        let saved = format!("{OLD_SERVER_LINES}- my own rule\n\n{OLD_MEMORY_SECTION}");
        let upgraded = upgraded_default_rules(&saved);
        assert!(upgraded.contains("the thread that started you"));
        assert!(upgraded.contains("- my own rule"));
        assert!(upgraded.contains("# Project memory") && upgraded.contains("handoff.md"));
        assert!(!upgraded.contains("lesson_add") && !upgraded.contains("the leader"));
        assert_eq!(upgraded_default_rules("- only mine"), "- only mine");
    }

    #[test]
    fn every_session_and_leader_starts_with_mirai_rules() {
        let projects = vec![Project { title: "a".into(), folder: "F:\\work".into(), worker_rules: "project rule".into(), ..Default::default() }];
        let rules = session_rules(&projects, Some("F:\\work"), "F:\\work");
        assert!(rules.starts_with(MIRAI_RULES));
        assert!(rules.ends_with("project rule"));
        assert!(leader_rules(None).starts_with(MIRAI_RULES));
        for tool in ["brain_overview", "brain_find", "brain_file", "brain_code", "brain_related", "brain_history", "brain_note"] {
            assert!(MIRAI_RULES.contains(tool), "{tool} missing from the rules");
        }
    }

    #[test]
    fn plain_message_is_unchanged() {
        assert_eq!(with_brain_notes("just do it", ""), "just do it");
    }

    #[test]
    fn project_rules_match_the_longest_folder() {
        let projects = vec![
            Project { title: "a".into(), folder: "F:\\work".into(), worker_rules: "outer".into(), ..Default::default() },
            Project { title: "b".into(), folder: "F:/work/inner".into(), worker_rules: "inner".into(), ..Default::default() },
        ];
        assert_eq!(rules_for_folder(&projects, "f:\\work\\inner\\src"), "inner");
        assert_eq!(rules_for_folder(&projects, "F:\\work\\other"), "outer");
    }

    #[test]
    fn old_check_command_is_read_but_never_written() {
        let project = Project {
            title: "test".into(),
            folder: "F:\\my\\project".into(),
            worker_rules: String::new(),
            pinned_files: Vec::new(),
            check_command: "npm test".into(),
        };
        let json = serde_json::to_string(&project).expect("serialize");
        assert!(!json.contains("check_command"));

        let old_json = r#"{"title":"old","folder":"F:\\old","worker_rules":"","check_command":"npm test"}"#;
        let old: Project = serde_json::from_str(old_json).expect("deserialize old");
        assert_eq!(old.check_command, "npm test");

        let without: Project = serde_json::from_str(r#"{"title":"old","folder":"F:\\old","worker_rules":""}"#).expect("deserialize");
        assert_eq!(without.check_command, "");
    }
}
