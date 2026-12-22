//! The title bar: Mirai mark and name, side bar toggle, back, forward, search, the `project / thread`
//! breadcrumb, Open IDE and the right panel toggle. The window buttons come from the title bar itself.

use gpui_kit::component::h_flex;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use ui::kit::shell::title_bar::{brand_block, title_bar_frame, title_bar_row};

use super::MmwmWindow;
use super::nav::Page;
use crate::look;

const MARK_PATH: &str = "logo/mirai-mark.svg";

/// Mirai's mark in the theme's ink, like the main window's title bar.
pub(crate) fn mirai_mark(height: Pixels, cx: &App) -> Svg {
    svg().path(MARK_PATH).text_color(look::ink(cx)).w(height).h(height).flex_none()
}

/// A title bar button: stops the press from dragging the window.
fn bar_button(id: &'static str, icon: &'static str, enabled: bool, cx: &App) -> Stateful<Div> {
    look::icon_button(id, icon, 28., cx).when(!enabled, |button| button.opacity(0.35)).on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
}

impl MmwmWindow {
    pub(crate) fn render_title_bar(&mut self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let left = h_flex()
            .w(look::SIDEBAR_WIDTH)
            .flex_none()
            .h_full()
            .items_center()
            .child(brand_block(px(92.), mirai_mark(px(16.), cx), cx))
            .child(bar_button("mmwm-toggle-sidebar", if self.show_sidebar { "layout-left-on" } else { "layout-left" }, true, cx).on_click(cx.listener(|this, _, _, cx| {
                this.show_sidebar = !this.show_sidebar;
                cx.notify();
            })))
            .child(bar_button("mmwm-back", "chevron-left", self.nav.can_go_back(), cx).on_click(cx.listener(|this, _, window, cx| this.go_back(window, cx))))
            .child(bar_button("mmwm-forward", "chevron-right", self.nav.can_go_forward(), cx).on_click(cx.listener(|this, _, window, cx| this.go_forward(window, cx))))
            .child(bar_button("mmwm-search", "search", true, cx).on_click(cx.listener(|this, _, window, cx| this.toggle_quick_switch(window, cx))));
        let open_ide = look::outline_button("mmwm-open-ide", "Open IDE", cx)
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_click(cx.listener(|this, _, _, cx| this.open_ide(cx)));
        let right_toggle = bar_button("mmwm-toggle-right", if self.show_right_panel { "layout-right-on" } else { "layout-right" }, true, cx).on_click(cx.listener(|this, _, _, cx| {
            this.show_right_panel = !this.show_right_panel;
            cx.notify();
        }));
        let row = title_bar_row().child(left).child(self.render_breadcrumb(cx)).child(div().flex_1()).child(open_ide).child(right_toggle).child(div().w(px(6.)));
        title_bar_frame(row, cx)
    }

    /// `project / thread` on a thread, the page name elsewhere.
    fn render_breadcrumb(&self, cx: &App) -> Div {
        let (project, title) = match self.page() {
            Page::Thread(thread_id) => match self.snapshot.thread_row(thread_id) {
                Some(row) => (Some(row.project_name.clone()), row.title.clone()),
                None => (None, self.thread_title_from_hub(thread_id)),
            },
            Page::Home => (None, String::new()),
            Page::NeedsYou => (None, "Needs you".into()),
            Page::History => (None, "History".into()),
        };
        h_flex()
            .pl(px(12.))
            .gap(px(6.))
            .items_center()
            .text_size(px(13.))
            .min_w_0()
            .children(project.map(|project| div().text_color(look::muted(cx)).child(project)))
            .when(!title.is_empty() && matches!(self.page(), Page::Thread(_)), |row| row.child(div().text_color(look::faint(cx)).child("/")))
            .child(div().truncate().font_weight(FontWeight::MEDIUM).text_color(look::ink(cx)).child(title))
    }

    /// A worker thread is not in the sidebar data; its title comes straight from the hub.
    pub(crate) fn thread_title_from_hub(&self, thread_id: &str) -> String {
        self.hub.read().thread(thread_id).map(crate::data::projects::thread_title).unwrap_or_default()
    }
}
