//! Top bar of the v2 design: mark, workspace and project pills, branch pill, the app menu, the search pill in the
//! window's middle, then the tool buttons and panel toggles. Window buttons come from the TitleBar itself.

mod app_menu;
mod project_items;
mod search;
mod tool_buttons;

use gpui_kit::*;
use ui::kit::shell::icon_button::bar_separator;
use ui::kit::shell::title_bar::{title_bar_frame, title_bar_row};

use crate::MiraiWindow;

impl MiraiWindow {
    pub(crate) fn render_title_bar(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let window_width = window.viewport_size().width;
        let recording = tool_buttons::render_recording_badge(cx);
        let left = self.render_title_left(cx);
        let row = title_bar_row();
        let row = if search::search_fits(window_width, recording.is_some()) {
            row.child(left.w(search::left_space(window_width)).flex_none()).child(self.render_title_search(window, cx))
        } else {
            row.child(left)
        };
        let row = row
            .child(div().flex_1())
            .children(recording)
            .child(self.render_mmwm_button(cx))
            .child(self.render_title_bell(cx))
            .child(self.render_theme_button(cx))
            .child(self.render_settings_button(cx))
            .child(bar_separator(cx))
            .children(self.render_layout_toggles(cx));
        title_bar_frame(row, cx)
    }
}
