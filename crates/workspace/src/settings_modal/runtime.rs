//! Puts the saved settings into the running app. Called every frame; it does nothing until the preferences were saved again
//! (a switch, a reset, an edit of settings.json), and then touches only what differs from the last time.

use super::*;
use agent::store::Preferences;
use editor_pane::editor_options::EditorOptions;
use gpui_kit::component::input::CursorBlink;
use gpui_kit::component::theme::Theme;

/// The settings the app has to be told about, as last applied.
#[derive(Clone, PartialEq, Debug)]
pub(super) struct RuntimeSettings {
    editor: EditorOptions,
    soft_wrap: bool,
    tab_size: usize,
    show_whitespace: bool,
    preview_tabs: bool,
    format_on_save: bool,
    minimap_on: bool,
    inline_blame: bool,
    sticky_scroll: bool,
    error_lens: bool,
    files_exclude: Vec<String>,
    search_exclude: Vec<String>,
    terminal_font_size: f32,
    terminal_font_family: String,
    corner_base: f32,
    cursor_blinks: bool,
    chat_on_left: bool,
    sounds: (bool, u8),
}

impl RuntimeSettings {
    pub(super) fn from_preferences(preferences: &Preferences) -> Self {
        Self {
            editor: EditorOptions {
                font_size: preferences.editor_font_size,
                font_family: preferences.editor_font_family.clone(),
                line_height: preferences.editor_line_height,
                use_tabs: preferences.editor_use_tabs,
                indent_guides: !preferences.editor_indent_guides_off,
                bracket_guides: !preferences.editor_bracket_guides_off,
                trim_trailing_whitespace: preferences.trim_trailing_whitespace,
                insert_final_newline: preferences.insert_final_newline,
                format_on_paste: preferences.format_on_paste,
                mouse_wheel_zoom: preferences.mouse_wheel_zoom,
                detect_indentation: !preferences.editor_detect_indentation_off,
                rulers: preferences.editor_rulers.iter().filter_map(|column| column.trim().parse().ok()).filter(|column| *column > 0).collect(),
            },
            soft_wrap: !preferences.editor_no_wrap,
            tab_size: if preferences.editor_tab_size == 0 { 4 } else { preferences.editor_tab_size },
            show_whitespace: preferences.editor_show_whitespace,
            preview_tabs: !preferences.editor_preview_tabs_off,
            format_on_save: !preferences.format_on_save_off,
            minimap_on: !preferences.editor_minimap_off,
            inline_blame: !preferences.editor_inline_blame_off,
            sticky_scroll: !preferences.editor_sticky_scroll_off,
            error_lens: preferences.editor_error_lens,
            files_exclude: preferences.files_exclude.clone(),
            search_exclude: preferences.search_exclude.clone(),
            terminal_font_size: preferences.terminal_font_size,
            terminal_font_family: preferences.terminal_font_family.clone(),
            corner_base: ui::kit::tokens::corner_base_px(&preferences.ui_corners, preferences.ui_radius),
            cursor_blinks: !preferences.editor_cursor_blink_off,
            chat_on_left: preferences.dock_on_left,
            sounds: (!preferences.ui_sounds_off, preferences.ui_volume.unwrap_or(agent::user_settings::defs_app::DEFAULT_SOUND_VOLUME as u8)),
        }
    }
}

#[derive(Default)]
pub(super) struct AppliedSettings {
    revision: u64,
    settings: Option<RuntimeSettings>,
}

impl MiraiWindow {
    /// Saves a font size the editor's Ctrl + wheel zoom chose, then applies any saved change.
    pub(crate) fn apply_settings_if_changed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.editor_pane.read(cx).has_requested_font_size() {
            if let Some(size) = self.editor_pane.update(cx, |pane, _| pane.take_requested_font_size()) {
                let mut preferences = agent::store::load_preferences();
                preferences.editor_font_size = size;
                agent::store::save_preferences(&preferences);
            }
        }
        let revision = agent::store::preferences_revision();
        let applied = &mut self.settings_modal.runtime;
        if applied.settings.is_some() && applied.revision == revision {
            return;
        }
        applied.revision = revision;
        let next = RuntimeSettings::from_preferences(&agent::store::load_preferences());
        let previous = applied.settings.replace(next.clone());
        self.apply_editor_settings(previous.as_ref(), &next, window, cx);
        self.apply_app_settings(previous.as_ref(), &next, window, cx);
    }

    fn apply_editor_settings(&mut self, previous: Option<&RuntimeSettings>, next: &RuntimeSettings, window: &mut Window, cx: &mut Context<Self>) {
        let changed = |read: &dyn Fn(&RuntimeSettings) -> bool| previous.is_none_or(|before| read(before) != read(next));
        self.editor_pane.update(cx, |pane, cx| {
            if previous.is_none_or(|before| before.editor != next.editor) {
                pane.set_options(next.editor.clone(), cx);
            }
            if changed(&|settings| settings.soft_wrap) {
                pane.set_soft_wrap(next.soft_wrap, window, cx);
            }
            if pane.tab_size() != next.tab_size {
                pane.set_tab_size(next.tab_size, cx);
            }
            if pane.show_whitespace() != next.show_whitespace {
                pane.set_show_whitespace(next.show_whitespace, window, cx);
            }
            if pane.preview_tabs() != next.preview_tabs {
                pane.set_preview_tabs(next.preview_tabs, cx);
            }
            pane.set_format_on_save(next.format_on_save);
            if changed(&|settings| settings.minimap_on) {
                pane.set_minimap_visible(next.minimap_on, cx);
            }
            if changed(&|settings| settings.inline_blame) || changed(&|settings| settings.sticky_scroll) {
                pane.set_git_options(next.inline_blame, next.sticky_scroll, cx);
            }
            if changed(&|settings| settings.error_lens) {
                pane.set_error_lens(next.error_lens, cx);
            }
        });
    }

    fn apply_app_settings(&mut self, previous: Option<&RuntimeSettings>, next: &RuntimeSettings, window: &mut Window, cx: &mut Context<Self>) {
        if previous.is_none_or(|before| before.files_exclude != next.files_exclude) {
            project_panel::set_files_exclude(next.files_exclude.clone());
            self.project_panel.update(cx, |panel, cx| panel.reload_tree(cx));
            crate::file_finder::forget_cached_file_lists();
        }
        if previous.is_none_or(|before| before.search_exclude != next.search_exclude) {
            search_panel::set_settings_exclude(next.search_exclude.clone());
        }
        if previous.is_none_or(|before| (before.terminal_font_size, &before.terminal_font_family) != (next.terminal_font_size, &next.terminal_font_family)) {
            terminal::set_font(next.terminal_font_size, &next.terminal_font_family);
        }
        if previous.is_none_or(|before| before.corner_base != next.corner_base) {
            ui::kit::tokens::set_corner_base(next.corner_base);
            window.refresh();
        }
        if previous.is_none_or(|before| before.cursor_blinks != next.cursor_blinks) {
            set_cursor_blinking(next.cursor_blinks, cx);
        }
        if self.dock_on_left != next.chat_on_left {
            self.dock_on_left = next.chat_on_left;
        }
        if previous.is_none_or(|before| before.sounds != next.sounds) {
            agent::sounds::reload_from_preferences();
        }
        cx.notify();
    }
}

fn set_cursor_blinking(blinks: bool, cx: &mut App) {
    let policy = if blinks { CursorBlink::default() } else { CursorBlink::steady() };
    Theme::update(cx, |theme| theme.cursor_blink = policy);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn default_preferences_read_as_the_apps_normal_look() {
        let settings = RuntimeSettings::from_preferences(&Preferences::default());
        assert_eq!(settings.editor, EditorOptions::default());
        assert!(settings.soft_wrap && settings.minimap_on && settings.format_on_save && settings.cursor_blinks);
        assert_eq!(settings.tab_size, 4);
        assert_eq!(settings.corner_base, 0.);
        assert!(settings.files_exclude.is_empty());
    }

    #[::core::prelude::v1::test]
    fn a_changed_preference_shows_in_the_runtime_settings() {
        let preferences = Preferences { editor_font_size: 18., editor_use_tabs: true, ui_corners: "round".into(), editor_cursor_blink_off: true, ..Default::default() };
        let settings = RuntimeSettings::from_preferences(&preferences);
        assert_eq!(settings.editor.font_size, 18.);
        assert!(settings.editor.use_tabs);
        assert_eq!(settings.corner_base, 8.);
        assert!(!settings.cursor_blinks);
        assert_ne!(settings, RuntimeSettings::from_preferences(&Preferences::default()));
    }
}
