//! Saved prompts for the composer "+" menu. Two lists: global (`~/.mirai/prompts.json`) and
//! project (`<project>/.mirai/prompts.json`).

use std::path::PathBuf;

use gpui_kit::component::menu::{PopupMenu, PopupMenuItem};
use gpui_kit::*;
use serde::{Deserialize, Serialize};

use crate::MiraiWindow;

const TITLE_MAX_CHARS: usize = 40;

/// Optional thread settings a preset applies when picked.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct PresetOptions {
    #[serde(default)]
    pub model: Option<String>,
    #[serde(default)]
    pub mode: Option<String>,
    #[serde(default)]
    pub effort: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct SavedPrompt {
    pub id: String,
    pub title: String,
    pub text: String,
    #[serde(flatten, default)]
    pub options: PresetOptions,
}

#[derive(Clone, Copy, PartialEq)]
pub(crate) enum PromptScope {
    Project,
    Global,
}

pub(crate) fn global_file() -> PathBuf {
    paths::mirai_dir().join("prompts.json")
}

/// `<project>/.mirai/prompts.json`; a project still holding the old `.hive/prompts.json` keeps using it.
pub(crate) fn project_file(project_root: &str) -> PathBuf {
    let new_file = PathBuf::from(project_root).join(".mirai").join("prompts.json");
    let old_file = PathBuf::from(project_root).join(".hive").join("prompts.json");
    if !new_file.exists() && old_file.exists() { old_file } else { new_file }
}

fn file_for(scope: PromptScope, project_root: &str) -> PathBuf {
    match scope {
        PromptScope::Project => project_file(project_root),
        PromptScope::Global => global_file(),
    }
}

pub(crate) fn load_prompts(file: &std::path::Path) -> Vec<SavedPrompt> {
    paths::safe_file::read_or_quarantine(file, |text| serde_json::from_str(text).ok()).unwrap_or_default()
}

pub(crate) fn save_prompts(file: &std::path::Path, prompts: &[SavedPrompt]) {
    let Ok(text) = serde_json::to_string_pretty(prompts) else { return };
    if let Err(error) = paths::safe_file::atomic_write(file, text.as_bytes()) {
        eprintln!("could not save prompts to {}: {error}", file.display());
    }
}

pub(crate) fn title_from_text(text: &str) -> String {
    let first_line = text.trim().lines().next().unwrap_or_default().trim();
    first_line.chars().take(TITLE_MAX_CHARS).collect()
}

fn new_prompt(text: &str) -> SavedPrompt {
    let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|time| time.as_nanos()).unwrap_or_default();
    SavedPrompt { id: nanos.to_string(), title: title_from_text(text), text: text.trim().to_string(), options: PresetOptions::default() }
}

fn add_prompt(scope: PromptScope, project_root: &str, text: &str) {
    if text.trim().is_empty() || (scope == PromptScope::Project && project_root.is_empty()) {
        return;
    }
    let file = file_for(scope, project_root);
    let mut prompts = load_prompts(&file);
    prompts.push(new_prompt(text));
    save_prompts(&file, &prompts);
}

pub(crate) fn delete_prompt(scope: PromptScope, project_root: &str, id: &str) {
    let file = file_for(scope, project_root);
    let mut prompts = load_prompts(&file);
    remove_prompt(&mut prompts, id);
    save_prompts(&file, &prompts);
}

fn remove_prompt(prompts: &mut Vec<SavedPrompt>, id: &str) {
    prompts.retain(|prompt| prompt.id != id);
}

/// Moves the prompt one place up (`-1`) or down (`1`); out-of-range moves do nothing.
fn shift_prompt(prompts: &mut [SavedPrompt], id: &str, direction: isize) {
    let Some(index) = prompts.iter().position(|prompt| prompt.id == id) else { return };
    let Some(target) = index.checked_add_signed(direction).filter(|target| *target < prompts.len()) else { return };
    prompts.swap(index, target);
}

pub(crate) fn move_prompt(scope: PromptScope, project_root: &str, id: &str, direction: isize) {
    let file = file_for(scope, project_root);
    let mut prompts = load_prompts(&file);
    shift_prompt(&mut prompts, id, direction);
    save_prompts(&file, &prompts);
}

/// Saves an existing prompt (`id` given) or appends a new one.
pub(crate) fn upsert_prompt(scope: PromptScope, project_root: &str, id: Option<&str>, title: &str, text: &str, options: PresetOptions) {
    if text.trim().is_empty() || (scope == PromptScope::Project && project_root.is_empty()) {
        return;
    }
    let file = file_for(scope, project_root);
    let mut prompts = load_prompts(&file);
    let title = if title.trim().is_empty() { title_from_text(text) } else { title.trim().to_string() };
    match id.and_then(|id| prompts.iter_mut().find(|prompt| prompt.id == id)) {
        Some(prompt) => {
            prompt.title = title;
            prompt.text = text.trim().to_string();
            prompt.options = options;
        }
        None => {
            let mut prompt = new_prompt(text);
            prompt.title = title;
            prompt.options = options;
            prompts.push(prompt);
        }
    }
    save_prompts(&file, &prompts);
}

/// Replace the box when it is empty, else add the prompt on a new line.
pub(crate) fn combined_text(current: &str, prompt: &str) -> String {
    if current.trim().is_empty() { prompt.to_string() } else { format!("{}\n{}", current.trim_end(), prompt) }
}

impl MiraiWindow {
    pub(crate) fn insert_saved_prompt(&mut self, prompt: &str, window: &mut Window, cx: &mut Context<Self>) {
        let current = self.composer.read(cx).value().to_string();
        self.set_composer_text(combined_text(&current, prompt), window, cx);
    }
}

/// Adds the saved-prompt sections to the "+" menu.
pub(crate) fn add_prompt_sections(mut menu: PopupMenu, view: &Entity<MiraiWindow>, project_root: &str, current_text: &str, window: &mut Window, cx: &mut Context<PopupMenu>) -> PopupMenu {
    let project_prompts = if project_root.is_empty() { Vec::new() } else { load_prompts(&project_file(project_root)) };
    let global_prompts = load_prompts(&global_file());
    menu = crate::prompt_presets::add_presets_submenu(menu.separator(), view, project_root, window, cx);
    menu = menu.separator();
    if project_prompts.is_empty() && global_prompts.is_empty() {
        menu = menu.item(PopupMenuItem::new("No saved prompts yet").disabled(true));
    }
    for (heading, prompts) in [("Project prompts", &project_prompts), ("Global prompts", &global_prompts)] {
        if prompts.is_empty() {
            continue;
        }
        menu = menu.label(heading);
        for prompt in prompts.iter() {
            let view = view.clone();
            let text = prompt.text.clone();
            menu = menu.item(PopupMenuItem::new(prompt.title.clone()).on_click(move |_, window, cx| view.update(cx, |this, cx| this.insert_saved_prompt(&text, window, cx))));
        }
    }
    menu = menu.separator();
    let manage_view = view.clone();
    menu = menu.item(PopupMenuItem::new("Manage prompts…").on_click(move |_, window, cx| manage_view.update(cx, |this, cx| this.open_prompts_drawer(window, cx))));
    let has_text = !current_text.trim().is_empty();
    let has_project = !project_root.is_empty();
    let save_text = current_text.to_string();
    let root = project_root.to_string();
    menu = menu.item(PopupMenuItem::new("Save to project").disabled(!has_text || !has_project).on_click({
        let (text, root) = (save_text.clone(), root.clone());
        move |_, _, _| add_prompt(PromptScope::Project, &root, &text)
    }));
    menu = menu.item(PopupMenuItem::new("Save globally").disabled(!has_text).on_click(move |_, _, _| add_prompt(PromptScope::Global, "", &save_text)));
    if !project_prompts.is_empty() || !global_prompts.is_empty() {
        menu = menu.submenu("Delete prompt", window, cx, move |submenu, _, _| {
            let mut submenu = ui::picker_menu(submenu);
            for (scope, prompts) in [(PromptScope::Project, &project_prompts), (PromptScope::Global, &global_prompts)] {
                for prompt in prompts.iter() {
                    let (id, root) = (prompt.id.clone(), root.clone());
                    submenu = submenu.item(PopupMenuItem::new(prompt.title.clone()).on_click(move |_, _, _| delete_prompt(scope, &root, &id)));
                }
            }
            submenu
        });
    }
    menu
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn prompts_round_trip_through_a_file() {
        let folder = std::env::temp_dir().join(format!("mirai-prompts-test-{}", std::process::id()));
        let file = folder.join(".mirai").join("prompts.json");
        assert!(load_prompts(&file).is_empty());
        let prompts = vec![new_prompt("First line\nsecond line")];
        save_prompts(&file, &prompts);
        let loaded = load_prompts(&file);
        assert_eq!(loaded, prompts);
        assert_eq!(loaded[0].title, "First line");
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[::core::prelude::v1::test]
    fn prompts_reorder_and_delete() {
        let mut prompts: Vec<SavedPrompt> = ["a", "b", "c"].iter().map(|name| SavedPrompt { id: name.to_string(), title: name.to_string(), text: name.to_string(), options: PresetOptions::default() }).collect();
        let order = |prompts: &[SavedPrompt]| prompts.iter().map(|prompt| prompt.id.clone()).collect::<Vec<_>>().join("");
        shift_prompt(&mut prompts, "a", 1);
        assert_eq!(order(&prompts), "bac");
        shift_prompt(&mut prompts, "b", -1);
        assert_eq!(order(&prompts), "bac");
        shift_prompt(&mut prompts, "c", 1);
        assert_eq!(order(&prompts), "bac");
        remove_prompt(&mut prompts, "a");
        assert_eq!(order(&prompts), "bc");
    }

    #[::core::prelude::v1::test]
    fn title_is_first_line_cut_to_forty_chars() {
        assert_eq!(title_from_text(&"a".repeat(60)).chars().count(), 40);
    }

    #[::core::prelude::v1::test]
    fn insert_replaces_when_empty_and_appends_otherwise() {
        assert_eq!(combined_text("  ", "hi"), "hi");
        assert_eq!(combined_text("one", "two"), "one\ntwo");
    }
}
