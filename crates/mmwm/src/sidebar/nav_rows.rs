//! New thread (Ctrl+N), Needs you (with the amber count) and History at the top of the sidebar.

use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::MmwmWindow;
use crate::look;
use crate::window::nav::Page;

/// One nav row: icon, label and the right side text.
pub(super) fn nav_row(id: &'static str, icon: &'static str, label: &'static str, selected: bool, cx: &App) -> Stateful<Div> {
    let hover = look::hover_fill(cx);
    h_flex()
        .id(id)
        .w_full()
        .h(px(30.))
        .px(px(10.))
        .gap(px(10.))
        .items_center()
        .cursor_pointer()
        .when(selected, |row| row.bg(look::selected_fill(cx)))
        .when(!selected, move |row| row.hover(move |style| style.bg(hover)))
        .child(ui::mirai_icon(icon).size(px(15.)).text_color(look::ink(cx)))
        .child(div().flex_1().text_size(px(13.)).font_weight(FontWeight::MEDIUM).child(label))
}

impl MmwmWindow {
    pub(super) fn render_nav_rows(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let waiting = self.snapshot.needs_you.len();
        let page = self.page().clone();
        let new_thread = nav_row("mmwm-nav-new", "plus", "New thread", page == Page::Home, cx)
            .child(look::mono_text("Ctrl+N", 11., look::muted(cx), cx))
            .on_click(cx.listener(|this, _, window, cx| this.new_chat(None, window, cx)));
        let needs_you = nav_row("mmwm-nav-needs", "sparkle", "Needs you", page == Page::NeedsYou, cx)
            .when(waiting > 0, |row| row.child(look::mono_text(format!("{waiting} waiting"), 11., look::amber(cx), cx)))
            .on_click(cx.listener(|this, _, window, cx| this.go_to(Page::NeedsYou, window, cx)));
        let history = nav_row("mmwm-nav-history", "clock", "History", page == Page::History, cx).on_click(cx.listener(|this, _, window, cx| this.go_to(Page::History, window, cx)));
        v_flex().pt(px(6.)).gap(px(2.)).child(new_thread).child(needs_you).child(history)
    }
}
