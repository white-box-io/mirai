//! Editor commands that talk to the thread composer, plus the per-language format switches for Settings.

use editor_pane::{AskAiAboutSelection, InlineAiEdit};
use gpui_kit::component::switch::Switch;
use gpui_kit::*;

use crate::{MiraiWindow, NoticeExt as _};
use crate::settings_view::setting_row;

impl MiraiWindow {
    pub(crate) fn on_ask_ai_about_selection(&mut self, _: &AskAiAboutSelection, window: &mut Window, cx: &mut Context<Self>) {
        let Some((_, block)) = self.editor_pane.read(cx).selection_snippet(cx) else { return };
        self.put_in_composer(format!("{block}\n\n"), window, cx);
    }

    /// Opens the prompt box under the selection; the answer comes back through `run_pending_ai_edit`.
    pub(crate) fn on_inline_ai_edit(&mut self, _: &InlineAiEdit, window: &mut Window, cx: &mut Context<Self>) {
        if !self.showing_file(cx) {
            return;
        }
        let started = self.editor_pane.update(cx, |pane, cx| pane.start_ai_prompt(window, cx));
        if !started {
            self.hub.read_notice("Select some code first (Ctrl+I edits the selection with AI)".to_string());
        }
    }

    pub(crate) fn put_in_composer(&mut self, text: String, window: &mut Window, cx: &mut Context<Self>) {
        let current = self.composer.read(cx).value().to_string();
        let combined = if current.trim().is_empty() { text } else { format!("{current}\n\n{text}") };
        self.page = crate::Page::Thread;
        self.set_composer_text(combined, window, cx);
        cx.notify();
    }

    pub(crate) fn toggle_editor_line_ending(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.editor_pane.update(cx, |pane, cx| pane.toggle_line_ending(window, cx));
    }

    pub(crate) fn set_editor_minimap(&mut self, on: bool, cx: &mut Context<Self>) {
        let mut preferences = agent::store::load_preferences();
        preferences.editor_minimap_off = !on;
        agent::store::save_preferences(&preferences);
        self.editor_pane.update(cx, |pane, cx| pane.set_minimap_visible(on, cx));
    }

    fn set_format_language(&mut self, group: &'static str, on: bool, cx: &mut Context<Self>) {
        let mut preferences = agent::store::load_preferences();
        preferences.format_on_save_languages.insert(group.to_string(), on);
        agent::store::save_preferences(&preferences);
        let languages = preferences.format_on_save_languages;
        self.editor_pane.update(cx, |pane, _| pane.set_format_languages(languages));
        cx.notify();
    }

    /// One Settings row per language; a language never switched follows the global "Format on save".
    pub(crate) fn format_language_rows(&mut self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let preferences = agent::store::load_preferences();
        editor_pane::FORMAT_GROUPS
            .iter()
            .map(|group| {
                let group: &'static str = group;
                let checked = preferences.format_on_save_languages.get(group).copied().unwrap_or(!preferences.format_on_save_off);
                let switch = Switch::new(SharedString::from(format!("format-lang-{group}"))).checked(checked).on_click(cx.listener(move |this, on: &bool, _, cx| this.set_format_language(group, *on, cx)));
                setting_row(&format!("Format {group} on save"), "Follows Format on save until you change it.", switch, cx)
            })
            .collect()
    }
}
