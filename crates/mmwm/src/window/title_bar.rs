//! The title bar: Mirai's mark, back, forward and the sidebar's toggle over the sidebar, then the tabs,
//! the right panel's toggle and Open IDE. The window buttons come from the bar itself.

use gpui_kit::component::TitleBar;
use gpui_kit::component::h_flex;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::MmwmWindow;
use super::nav::Page;
use crate::kit::{Sound, ghost_button, icon_button, play};
use crate::look;

const MARK_PATH: &str = "logo/mirai-mark.svg";
/// Wide enough for the window's own buttons, so the bar's bottom line runs under them.
const WINDOW_BUTTONS: Pixels = px(160.);

/// A bar button: a press on it never drags the window.
fn bar_button(id: &'static str, icon: &'static str, tip: &'static str, enabled: bool, cx: &App) -> Stateful<Div> {
    icon_button(id, icon, tip, 28., cx).when(!enabled, |button| button.opacity(0.35)).on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
}

fn brand(cx: &App) -> Div {
    let mark = svg().path(MARK_PATH).text_color(look::ink(cx)).size(px(16.)).flex_none();
    h_flex().pl(px(16.)).gap(px(8.)).items_center().child(mark).child(div().font_weight(FontWeight::SEMIBOLD).child("Mirai"))
}

impl MmwmWindow {
    pub(super) fn render_title_bar(&mut self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let left = h_flex()
            .when(self.show_sidebar, |left| left.w(look::SIDEBAR_WIDTH))
            .flex_none()
            .h_full()
            .pr(px(8.))
            .gap(px(2.))
            .items_center()
            .child(brand(cx))
            .child(div().flex_1().min_w(px(12.)))
            .child(bar_button("mmwm-back", "chevron-left", "Back  Alt Left", self.nav.can_go_back(), cx).on_click(cx.listener(|this, _, window, cx| this.go_back(window, cx))))
            .child(bar_button("mmwm-forward", "chevron-right", "Forward  Alt Right", self.nav.can_go_forward(), cx).on_click(cx.listener(|this, _, window, cx| this.go_forward(window, cx))))
            .child(
                bar_button("mmwm-toggle-sidebar", if self.show_sidebar { "layout-left-on" } else { "layout-left" }, "Sidebar  Ctrl B", true, cx)
                    .on_click(cx.listener(|this, _, _, cx| this.toggle_sidebar(cx))),
            );
        let open_ide = ghost_button("mmwm-open-ide", "editor", "Open IDE", cx)
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_click(cx.listener(|this, _, _, cx| this.open_ide(cx)));
        let panel_toggle = matches!(self.page(), Page::Thread(_)).then(|| {
            bar_button("mmwm-toggle-panel", if self.show_right_panel { "layout-right-on" } else { "layout-right" }, "Right panel  Ctrl Alt B", true, cx)
                .on_click(cx.listener(|this, _, _, cx| this.toggle_right_panel(cx)))
        });
        let line_start = if self.show_sidebar { look::SIDEBAR_WIDTH } else { px(0.) };
        // The line under the bar is the card's top edge; the shown tab covers it, so tab and card are one piece.
        let line = div().absolute().bottom_0().left(line_start).right(-WINDOW_BUTTONS).h(px(1.)).bg(look::hairline(cx));
        let row = h_flex().relative().size_full().items_center().child(line).child(left).child(self.render_tabs(cx)).children(panel_toggle).child(open_ide).child(div().w(px(6.)));
        TitleBar::new().pl(px(0.)).h(look::TITLE_BAR_HEIGHT).border_b_0().bg(look::shell_bg(cx)).child(row)
    }

    pub(crate) fn toggle_sidebar(&mut self, cx: &mut Context<Self>) {
        self.show_sidebar = !self.show_sidebar;
        play(if self.show_sidebar { Sound::PanelOpen } else { Sound::PanelClose });
        self.save_layout(cx);
        cx.notify();
    }

    pub(crate) fn toggle_right_panel(&mut self, cx: &mut Context<Self>) {
        self.show_right_panel = !self.show_right_panel;
        play(if self.show_right_panel { Sound::PanelOpen } else { Sound::PanelClose });
        self.save_layout(cx);
        cx.notify();
    }
}
