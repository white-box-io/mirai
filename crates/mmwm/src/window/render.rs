//! The window's layout: the title bar with the tabs on top, the sidebar on the shell, and one card for the page,
//! the composer under it and, on a thread, the right panel. The card joins the bar and the sidebar with hairlines.

use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::MmwmWindow;
use super::actions::*;
use super::nav::Page;
use super::regions::{Region, kept};
use crate::look;

impl Render for MmwmWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let card = self.render_card(window, cx);
        let sidebar = self.show_sidebar.then(|| div().w(look::SIDEBAR_WIDTH).h_full().flex_none().child(kept(&self.regions.sidebar)));
        let root = v_flex().id("mmwm-root");
        on_actions(root, cx)
            .key_context(KEY_CONTEXT)
            .track_focus(&self.focus_handle)
            .on_key_down(cx.listener(Self::on_plain_key))
            .relative()
            .size_full()
            .bg(look::shell_bg(cx))
            .text_color(look::ink(cx))
            .text_size(look::TEXT_UI)
            .child(self.regions.frame.clone())
            .child(h_flex().flex_1().min_h_0().w_full().items_stretch().children(sidebar).child(card))
            .children(self.render_restore_dialog(cx))
            .children(self.render_quick_switch(window, cx))
    }
}

impl MmwmWindow {
    pub(super) fn render_region(&mut self, region: Region, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        match region {
            Region::Frame => self.render_title_bar(cx).into_any_element(),
            Region::Sidebar => self.render_sidebar(window, cx).into_any_element(),
            Region::Page => self.render_page(window, cx),
            Region::Panel => self.render_right_panel(cx),
        }
    }

    /// The pages that keep what they drew. Home is drawn with the frame, around its composer.
    fn render_page(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let (key, page) = match self.page().clone() {
            Page::Home => return div().into_any_element(),
            Page::Thread(thread_id) => (format!("thread-{thread_id}"), self.render_thread_page(window, cx).into_any_element()),
            Page::Review(thread_id) => (format!("review-{thread_id}"), self.render_review_page(&thread_id, window, cx).into_any_element()),
            Page::PullRequest(thread_id) => (format!("pull-request-{thread_id}"), self.render_pull_request_page(&thread_id, cx).into_any_element()),
            Page::NeedsYou => ("needs-you".into(), self.render_needs_you(cx).into_any_element()),
            Page::History => ("history".into(), self.render_history(cx).into_any_element()),
        };
        ui::motion::page_enter(div().size_full().child(page), SharedString::from(format!("mmwm-page-{key}")))
    }

    fn render_card(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let middle = match self.page() {
            Page::Home => self.render_home(window, cx).into_any_element(),
            Page::Thread(_) => self.render_chat_column(window, cx).into_any_element(),
            _ => div().size_full().child(kept(&self.regions.page)).into_any_element(),
        };
        let panel = (self.show_right_panel && matches!(self.page(), Page::Thread(_))).then(|| {
            let edge = div().w(look::RIGHT_PANEL_WIDTH).h_full().flex_none().border_l_1().border_color(look::hairline(cx));
            edge.child(ui::motion::pane_enter(div().size_full().child(kept(&self.regions.panel)), "mmwm-right-panel"))
        });
        h_flex()
            .flex_1()
            .min_w_0()
            .h_full()
            .items_stretch()
            .bg(look::card_bg(cx))
            .border_t_1()
            .when(self.show_sidebar, |card| card.border_l_1())
            .border_color(look::hairline(cx))
            .child(div().flex_1().min_w_0().h_full().child(middle))
            .children(panel)
    }

    /// A thread: the chat, the working line, then the composer.
    fn render_chat_column(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let composer = self.render_composer(window, cx);
        let column = |content: AnyElement| h_flex().w_full().justify_center().px(px(24.)).child(div().w_full().max_w(look::CHAT_WIDTH).child(content));
        v_flex()
            .size_full()
            .child(div().flex_1().min_h_0().w_full().child(kept(&self.regions.page)))
            .children(self.render_working_line(cx).map(column))
            .child(column(composer.into_any_element()).pb(px(16.)).pt(px(4.)))
    }
}
