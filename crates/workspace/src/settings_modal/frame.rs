use super::*;
use ui::kit::menu::dialog_edge_shadow;
use ui::kit::shell::icon_button::small_icon_button;
use ui::kit::tokens::{border, corner, foreground, is_dark, space, text_ui_sm};

const MODAL_MAX_WIDTH: f32 = 1200.;
const MODAL_MAX_HEIGHT: f32 = 800.;
const MODAL_MARGIN: f32 = 24.;
const FOOTER_HEIGHT: f32 = 48.;
const CLOSE_BUTTON_INSET: f32 = 12.;
const MODAL_RADIUS: f32 = 14.;
/// The calm reading column every page sits in.
const PAGE_MAX_WIDTH: f32 = 820.;
const SCRIM_OPACITY_DARK: f32 = 0.5;
const SCRIM_OPACITY_LIGHT: f32 = 0.28;

/// The modal's size: its maximum, or the window minus a margin on every side.
pub(super) fn modal_size(viewport_width: f32, viewport_height: f32) -> (f32, f32) {
    let width = MODAL_MAX_WIDTH.min(viewport_width - MODAL_MARGIN * 2.).max(0.);
    let height = MODAL_MAX_HEIGHT.min(viewport_height - MODAL_MARGIN * 2.).max(0.);
    (width, height)
}

impl MiraiWindow {
    /// The scrim and the modal, or None while settings are closed.
    pub(crate) fn render_settings_modal(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let tab = self.settings_modal.open?;
        let _preferences_snapshot = super::preferences::begin_preferences_snapshot();
        if self.settings_modal.focus_pending {
            self.settings_modal.focus_pending = false;
            let focus = self.settings_modal.focus.clone();
            window.defer(cx, move |window, cx| window.focus(&focus, cx));
        }
        let viewport = window.viewport_size();
        let (width, height) = modal_size(f32::from(viewport.width), f32::from(viewport.height));
        let scrim_color = gpui::black().opacity(if is_dark(cx) { SCRIM_OPACITY_DARK } else { SCRIM_OPACITY_LIGHT });
        let scrim = div().id("settings-scrim").absolute().inset_0().bg(scrim_color).on_mouse_down(MouseButton::Left, cx.listener(|this, _, _, cx| this.close_settings_modal(cx)));
        let content = v_flex().flex_1().min_w_0().h_full().child(self.render_settings_body(tab, window, cx)).child(self.render_settings_footer(cx));
        let modal = h_flex()
            .id("settings-modal")
            .key_context("SettingsModal")
            .track_focus(&self.settings_modal.focus)
            .capture_key_down(cx.listener(|this, event: &KeyDownEvent, _, cx| {
                if event.keystroke.key == "escape" {
                    this.close_settings_modal(cx);
                    cx.stop_propagation();
                }
            }))
            .occlude()
            .relative()
            .w(px(width))
            .h(px(height))
            .overflow_hidden()
            .rounded(corner(MODAL_RADIUS))
            .bg(theme::palette(cx).panel)
            .text_color(foreground(cx))
            .shadow(dialog_edge_shadow(cx))
            .child(self.render_settings_nav(tab, window, cx))
            .child(content)
            .child(self.render_settings_close_button(cx));
        Some(div().id("settings-overlay").absolute().inset_0().flex().items_center().justify_center()
            .child(ui::motion::fade_in(scrim, "settings-scrim-enter", ui::motion::POP_ENTER))
            .child(ui::motion::enter(modal, "settings-modal-enter", ui::motion::PAGE_ENTER, ui::motion::Easing::EaseOutQuint, ui::motion::Start::Below(10.)))
            // The browser page is a native window above GPUI: it steps aside while the modal covers it.
            .child(crate::browser_overlay::overlay_probe())
            .into_any_element())
    }

    fn render_settings_close_button(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        div().absolute().top(px(CLOSE_BUTTON_INSET)).right(px(CLOSE_BUTTON_INSET)).child(
            small_icon_button("settings-close", "close", cx)
                .tooltip("Close (Esc)")
                .on_click(cx.listener(|this, _, _, cx| this.close_settings_modal(cx))),
        )
    }

    fn render_settings_body(&mut self, tab: SettingsTab, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let body = self.render_settings_content(tab, window, cx);
        div().id("settings-body").flex_1().min_h_0().w_full().overflow_y_scrollbar().child(v_flex().w_full().items_center().px(px(32.)).py(px(36.)).child(v_flex().w_full().max_w(px(PAGE_MAX_WIDTH)).gap(space(4.)).child(body)))
    }

    fn render_settings_footer(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let muted = cx.theme().muted_foreground;
        h_flex()
            .flex_none()
            .h(px(FOOTER_HEIGHT))
            .w_full()
            .px(px(32.))
            .items_center()
            .justify_between()
            .border_t_1()
            .border_color(border(cx))
            .child(div().text_size(text_ui_sm(cx)).text_color(muted).child("Saved automatically"))
            .child(Button::new("open-settings-json").outline().label("Open settings.json").on_click(cx.listener(|this, _, window, cx| this.open_settings_json(window, cx))))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn a_big_window_shows_the_modal_at_its_full_size() {
        assert_eq!(modal_size(1920., 1080.), (1200., 800.));
    }

    #[::core::prelude::v1::test]
    fn the_modal_shrinks_with_the_window_and_keeps_a_margin() {
        assert_eq!(modal_size(700., 500.), (652., 452.));
        assert_eq!(modal_size(10., 10.), (0., 0.));
    }
}
