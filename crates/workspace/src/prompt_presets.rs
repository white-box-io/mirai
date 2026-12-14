//! Task presets: saved prompts with placeholders and optional model, mode and effort.
//! Built-in presets ship with the app; user presets live in the saved-prompts files.

use gpui_kit::component::menu::{PopupMenu, PopupMenuItem};
use gpui_kit::*;
use hub::HubCall;

use crate::MiraiWindow;
use crate::saved_prompts::{PresetOptions, SavedPrompt, global_file, load_prompts, project_file};

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct PresetContext {
    pub file: String,
    pub selection: String,
    pub error: String,
    pub branch: String,
}

/// Replaces `{file}`, `{selection}`, `{error}` and `{branch}`; other braces stay as written.
pub(crate) fn fill_placeholders(template: &str, context: &PresetContext) -> String {
    template.replace("{file}", &context.file).replace("{selection}", &context.selection).replace("{error}", &context.error).replace("{branch}", &context.branch)
}

fn built_in(id: &str, title: &str, text: &str) -> SavedPrompt {
    SavedPrompt { id: id.to_string(), title: title.to_string(), text: text.to_string(), options: PresetOptions::default() }
}

pub(crate) fn built_in_presets() -> Vec<SavedPrompt> {
    vec![
        built_in(
            "builtin-fix-bug",
            "Fix bug",
            "Fix this bug.\nFile: {file}\nBranch: {branch}\nCode:\n{selection}\nError:\n{error}\n\nFind the root cause first. Make the smallest fix. Say how to check it.",
        ),
        built_in(
            "builtin-php-endpoint",
            "Add API endpoint (PHP)",
            "Add a new PHP API endpoint next to {file}.\nFollow the style of the existing endpoints.\nUse prepared statements. Validate every input. Return JSON with the right status codes.\nNever trust the request for paid status or ids.\nSay how to call it with curl.",
        ),
        built_in(
            "builtin-review-changes",
            "Review my changes",
            "Review my uncommitted changes on branch {branch}.\nLook for bugs, security holes, missing edge cases and broken callers.\nList problems by file with a short fix for each. Do not edit anything.",
        ),
        built_in(
            "builtin-sql-migration",
            "Write SQL migration",
            "Write a SQL migration for this change:\n{selection}\n\nUse AUTO_INCREMENT ids. Add the matching rollback. Keep it safe to run twice. Target MySQL 5.7.",
        ),
    ]
}

/// A saved prompt counts as a preset when it uses a placeholder or sets model, mode or effort.
pub(crate) fn is_preset(prompt: &SavedPrompt) -> bool {
    let has_placeholder = ["{file}", "{selection}", "{error}", "{branch}"].iter().any(|placeholder| prompt.text.contains(placeholder));
    has_placeholder || prompt.options.model.is_some() || prompt.options.mode.is_some() || prompt.options.effort.is_some()
}

fn all_presets(project_root: &str) -> Vec<SavedPrompt> {
    let mut presets = built_in_presets();
    if !project_root.is_empty() {
        presets.extend(load_prompts(&project_file(project_root)).into_iter().filter(is_preset));
    }
    presets.extend(load_prompts(&global_file()).into_iter().filter(is_preset));
    presets
}

/// Adds the "Presets" submenu to the "+" menu. Shift+click fills and sends at once.
pub(crate) fn add_presets_submenu(menu: PopupMenu, view: &Entity<MiraiWindow>, project_root: &str, window: &mut Window, cx: &mut Context<PopupMenu>) -> PopupMenu {
    let view = view.clone();
    let project_root = project_root.to_string();
    menu.submenu("Presets", window, cx, move |submenu, _, _| {
        let mut submenu = ui::picker_menu(submenu);
        for preset in all_presets(&project_root) {
            let view = view.clone();
            let title = preset.title.clone();
            submenu = submenu.item(PopupMenuItem::new(title).on_click(move |event, window, cx| {
                let send_now = event.modifiers().shift;
                let preset = preset.clone();
                view.update(cx, |this, cx| this.apply_preset(&preset, send_now, window, cx));
            }));
        }
        submenu
    })
}

impl MiraiWindow {
    fn preset_context(&self, cx: &App) -> PresetContext {
        let pane = self.editor_pane.read(cx);
        PresetContext {
            file: pane.active_file_path().map(|path| path.display().to_string()).unwrap_or_default(),
            selection: pane.selection_snippet(cx).map(|(_, block)| block).unwrap_or_default(),
            error: cx.read_from_clipboard().and_then(|item| item.text()).unwrap_or_default(),
            branch: self.git_branch.clone().unwrap_or_default(),
        }
    }

    pub(crate) fn apply_preset(&mut self, preset: &SavedPrompt, send_now: bool, window: &mut Window, cx: &mut Context<Self>) {
        let text = fill_placeholders(&preset.text, &self.preset_context(cx));
        self.set_composer_text(text, window, cx);
        self.apply_preset_options(&preset.options);
        if send_now {
            self.send_message(window, cx);
        }
    }

    fn apply_preset_options(&self, options: &PresetOptions) {
        let Some(thread_id) = self.selected_thread.clone() else { return };
        if let Some(model) = options.model.clone() {
            self.hub.send(HubCall::ThreadSetModel { thread_id: thread_id.clone(), model });
        }
        if let Some(mode_id) = options.mode.clone() {
            self.hub.send(HubCall::ThreadSetMode { thread_id: thread_id.clone(), mode_id });
        }
        if let Some(effort) = options.effort.clone() {
            self.hub.send(HubCall::ThreadSetEffort { thread_id, effort });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn context() -> PresetContext {
        PresetContext { file: "src/a.php".into(), selection: "echo 1;".into(), error: "boom".into(), branch: "main".into() }
    }

    #[::core::prelude::v1::test]
    fn placeholders_are_filled() {
        let text = fill_placeholders("{file} on {branch}: {error}\n{selection}", &context());
        assert_eq!(text, "src/a.php on main: boom\necho 1;");
    }

    #[::core::prelude::v1::test]
    fn missing_values_become_empty_and_unknown_braces_stay() {
        let text = fill_placeholders("[{file}] {other}", &PresetContext::default());
        assert_eq!(text, "[] {other}");
    }

    #[::core::prelude::v1::test]
    fn repeated_placeholders_are_all_filled() {
        assert_eq!(fill_placeholders("{branch}/{branch}", &context()), "main/main");
    }

    #[::core::prelude::v1::test]
    fn four_built_in_presets_exist() {
        let titles: Vec<String> = built_in_presets().into_iter().map(|preset| preset.title).collect();
        assert_eq!(titles, ["Fix bug", "Add API endpoint (PHP)", "Review my changes", "Write SQL migration"]);
    }

    #[::core::prelude::v1::test]
    fn plain_prompts_are_not_presets() {
        assert!(!is_preset(&built_in("a", "a", "just text")));
        assert!(is_preset(&built_in("b", "b", "look at {file}")));
    }

    #[::core::prelude::v1::test]
    fn old_saved_data_loads_without_new_fields() {
        let old = r#"[{"id":"1","title":"t","text":"x"}]"#;
        let prompts: Vec<SavedPrompt> = serde_json::from_str(old).unwrap();
        assert_eq!(prompts[0].options, PresetOptions::default());
    }
}
