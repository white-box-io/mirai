//! New thread, Search, Needs you (with the amber count) and History on top of the sidebar.

use gpui_kit::component::v_flex;
use gpui_kit::*;

use super::row_shape;
use crate::MmwmWindow;
use crate::kit::{Sound, play};
use crate::look;
use crate::window::nav::Page;

fn nav_row(id: &'static str, icon: &'static str, label: &'static str, hint: Option<(String, Hsla)>, selected: bool, cx: &App) -> Stateful<Div> {
    row_shape(id, Some(look::NAV_ROW_HEIGHT), selected, cx)
        .child(ui::mirai_icon(icon).size(px(15.)).text_color(if selected { look::ink(cx) } else { look::muted(cx) }))
        .child(div().flex_1().font_weight(FontWeight::MEDIUM).child(label))
        .children(hint.map(|(text, color)| look::number(text, color, cx)))
}

impl MmwmWindow {
    pub(super) fn render_nav_rows(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let page = self.page().clone();
        let muted = look::muted(cx);
        let waiting = self.waiting_items().len();
        let new_thread = nav_row("mmwm-nav-new", "plus", "New thread", Some(("Ctrl N".into(), muted)), page == Page::Home, cx)
            .on_click(cx.listener(|this, _, window, cx| this.start_new_thread(None, window, cx)));
        let search = nav_row("mmwm-nav-search", "search", "Search", Some(("Ctrl K".into(), muted)), false, cx).on_click(cx.listener(|this, _, window, cx| this.toggle_quick_switch(window, cx)));
        let needs_hint = (waiting > 0).then(|| (waiting.to_string(), look::amber(cx)));
        let needs_you = nav_row("mmwm-nav-needs", "sparkle", "Needs you", needs_hint, page == Page::NeedsYou, cx).on_click(cx.listener(|this, _, window, cx| {
            play(Sound::Select);
            this.go_to(Page::NeedsYou, window, cx);
        }));
        let history = nav_row("mmwm-nav-history", "clock", "History", None, page == Page::History, cx).on_click(cx.listener(|this, _, window, cx| {
            play(Sound::Select);
            this.go_to(Page::History, window, cx);
        }));
        v_flex().flex_none().px(px(8.)).pt(px(8.)).gap(px(2.)).child(new_thread).child(search).child(needs_you).child(history)
    }
}
