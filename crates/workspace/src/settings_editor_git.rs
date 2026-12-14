//! Editor settings rows for inline git blame and sticky scroll.

use gpui_kit::component::switch::Switch;
use gpui_kit::*;

use crate::MiraiWindow;
use crate::settings_view::setting_row;

impl MiraiWindow {
    pub(crate) fn editor_git_setting_rows(&mut self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let preferences = agent::store::load_preferences();
        let blame_switch = Switch::new("editor-inline-blame").checked(!preferences.editor_inline_blame_off).on_click(cx.listener(|this, on: &bool, _, cx| {
            agent::sounds::play(agent::sounds::Sound::Toggle);
            let mut preferences = agent::store::load_preferences();
            preferences.editor_inline_blame_off = !*on;
            agent::store::save_preferences(&preferences);
            this.apply_editor_git_options(cx);
        }));
        let sticky_switch = Switch::new("editor-sticky-scroll").checked(!preferences.editor_sticky_scroll_off).on_click(cx.listener(|this, on: &bool, _, cx| {
            agent::sounds::play(agent::sounds::Sound::Toggle);
            let mut preferences = agent::store::load_preferences();
            preferences.editor_sticky_scroll_off = !*on;
            agent::store::save_preferences(&preferences);
            this.apply_editor_git_options(cx);
        }));
        vec![
            setting_row("Inline blame", "Faint author, age and commit message after the cursor line.", blame_switch, cx),
            setting_row("Sticky scroll", "Keep the enclosing class and function lines pinned at the top while scrolling.", sticky_switch, cx),
        ]
    }

    pub(crate) fn apply_editor_git_options(&mut self, cx: &mut Context<Self>) {
        let preferences = agent::store::load_preferences();
        self.editor_pane.update(cx, |pane, cx| pane.set_git_options(!preferences.editor_inline_blame_off, !preferences.editor_sticky_scroll_off, cx));
        cx.notify();
    }
}
