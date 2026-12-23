//! The window's layout: title bar on top, the sidebar on the shell, and one white card holding the page
//! and, on a thread, the right panel (joined, with a divider). The quick switch lies over everything.

use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::MmwmWindow;
use super::actions::*;
use super::nav::Page;
use crate::look;

/// Space between the card and the window's right and bottom edges.
const CARD_GAP: Pixels = px(8.);

impl Render for MmwmWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let sidebar = self.show_sidebar.then(|| self.render_sidebar(window, cx));
        let card = self.render_card(window, cx);
        let body = h_flex().flex_1().min_h_0().w_full().children(sidebar).child(div().flex_1().min_w_0().h_full().pr(CARD_GAP).pb(CARD_GAP).when(!self.show_sidebar, |area| area.pl(CARD_GAP)).child(card));
        let overlay = self.render_quick_switch(window, cx);
        let root = v_flex().id("mmwm-root");
        on_tab_actions(root, cx)
            .key_context(KEY_CONTEXT)
            .track_focus(&self.focus_handle)
            .on_action(cx.listener(Self::on_new_chat))
            .on_action(cx.listener(Self::on_quick_switch))
            .on_action(cx.listener(Self::on_add_to_queue))
            .on_action(cx.listener(Self::on_show_needs_you))
            .on_action(cx.listener(Self::on_toggle_sidebar))
            .on_action(cx.listener(Self::on_toggle_right_panel))
            .on_action(cx.listener(Self::on_go_back))
            .on_action(cx.listener(Self::on_go_forward))
            .relative()
            .size_full()
            .bg(look::shell_bg(cx))
            .text_color(look::ink(cx))
            .text_size(px(13.))
            .child(self.render_title_bar(cx))
            .child(body)
            .children(overlay)
    }
}

impl MmwmWindow {
    fn render_card(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let page = match self.page().clone() {
            Page::Home => self.render_home(window, cx).into_any_element(),
            Page::Thread(_) => self.render_thread_page(window, cx).into_any_element(),
            Page::NeedsYou => self.render_needs_you(window, cx).into_any_element(),
            Page::History => self.render_history(window, cx).into_any_element(),
        };
        // Each page fades in with a short rise when it changes; the panel slides in from the right.
        let page_key = match self.page() {
            Page::Home => "home".to_string(),
            Page::Thread(thread_id) => format!("thread-{thread_id}"),
            Page::NeedsYou => "needs-you".to_string(),
            Page::History => "history".to_string(),
        };
        let page = ui::motion::page_enter(div().size_full().child(page), SharedString::from(format!("mmwm-page-{page_key}")));
        let tab_key = format!("{:?}", self.right_tab);
        let right_panel = match self.page().clone() {
            Page::Thread(thread_id) if self.show_right_panel => {
                let panel = self.render_right_panel(&thread_id, window, cx);
                Some(ui::motion::pane_enter(div().size_full().child(panel), SharedString::from(format!("mmwm-panel-{thread_id}-{tab_key}"))))
            }
            _ => None,
        };
        h_flex()
            .size_full()
            .overflow_hidden()
            .bg(look::card_bg(cx))
            .border_1()
            .border_color(look::hairline(cx))
            .child(div().flex_1().min_w_0().h_full().relative().child(page))
            .children(right_panel.map(|panel| div().w(look::RIGHT_PANEL_WIDTH).flex_none().h_full().border_l_1().border_color(look::hairline(cx)).child(panel)))
    }
}
