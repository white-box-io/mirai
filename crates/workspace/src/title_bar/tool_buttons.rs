//! The right side of the bar: recording badge, multi work mode, notifications, light or dark, settings and the three
//! panel toggles.

use gpui_kit::component::ActiveTheme as _;
use gpui_kit::component::button::Button;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use ui::kit::shell::icon_button::{held_icon_button, icon_button};
use ui::kit::shell::title_bar::{LayoutPanel, layout_toggle_button, recording_badge};

use crate::MiraiWindow;
use crate::keymap::{KEY_CONTEXT, OpenSettings, ToggleTheme};

/// A red "REC 00:12" while the window is being recorded.
pub(super) fn render_recording_badge(cx: &App) -> Option<Div> {
    let seconds = crate::browser::studio::window_recorder::elapsed_seconds()?;
    Some(recording_badge(seconds, cx))
}

fn unread_badge(unread: usize, cx: &App) -> Div {
    div()
        .absolute()
        .top(px(-2.))
        .right(px(-2.))
        .min_w(px(14.))
        .h(px(14.))
        .px_1()
        .rounded_full()
        .bg(cx.theme().primary)
        .text_color(cx.theme().primary_foreground)
        .text_size(ui::kit::scale::TypeStyle::Caption.size(cx))
        .flex()
        .items_center()
        .justify_center()
        .child(if unread > 9 { "9+".to_string() } else { unread.to_string() })
}

impl MiraiWindow {
    /// Opens multi work mode, the window for agents on many projects at once (Ctrl+Alt+M).
    pub(super) fn render_mmwm_button(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        icon_button("open-mmwm", "workmode", false, cx)
            .tooltip("Multi work mode (Ctrl+Alt+M)")
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_click(cx.listener(|this, _, _, cx| this.open_multi_work_mode(cx)))
    }

    pub(super) fn render_title_bell(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let unread = self.notice_center.unread();
        let button = held_icon_button("notifications-toggle", "bell", self.notice_center.is_open(), cx)
            .tooltip("Notifications")
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_click(cx.listener(|this, _, window, cx| this.toggle_notifications(window, cx)));
        div().relative().flex_none().child(button).when(unread > 0, |bell| bell.child(unread_badge(unread, cx)))
    }

    pub(super) fn render_theme_button(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let dark = self.hub.read().dark_theme;
        icon_button("theme-toggle", if dark { "sun" } else { "moon" }, false, cx)
            .tooltip("Light or dark")
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_click(cx.listener(|this, _, window, cx| this.on_toggle_theme(&ToggleTheme, window, cx)))
    }

    pub(super) fn render_settings_button(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        icon_button("settings", "settings", self.settings_modal_open(), cx)
            .tooltip_with_action("Settings", &OpenSettings, Some(KEY_CONTEXT))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_click(cx.listener(|this, _, _, cx| this.toggle_settings_modal(cx)))
    }

    /// Side bar, bottom panel and chat panel toggles, each brighter while its panel is open.
    pub(super) fn render_layout_toggles(&self, cx: &mut Context<Self>) -> [Button; 3] {
        [
            layout_toggle_button(LayoutPanel::Left, self.show_sidebar, cx)
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_click(cx.listener(|this, _, _, cx| this.toggle_sidebar(cx))),
            layout_toggle_button(LayoutPanel::Bottom, self.bottom_open, cx)
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_click(cx.listener(|this, _, _, cx| this.toggle_bottom_panel(cx))),
            layout_toggle_button(LayoutPanel::Right, self.chat_open, cx)
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_click(cx.listener(|this, _, _, cx| this.toggle_dock(cx))),
        ]
    }
}
