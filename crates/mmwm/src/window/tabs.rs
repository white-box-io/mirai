//! Open threads as tabs in the title bar, so work on several projects is one click (or Ctrl+1..9) away.
//! Opening a thread adds its tab; closing the shown tab moves to its neighbour, or Home when none is left.
//! A tab shows the status ring, the project and the title; its × shows on hover and on the shown tab.

use gpui_kit::component::h_flex;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::MmwmWindow;
use super::nav::Page;
use crate::data::thread_status::{RowPhase, row_phase};
use crate::look;
use crate::sidebar::{status_ring, unread_dot};

const TAB_MAX_WIDTH: Pixels = px(210.);
const TAB_HEIGHT: Pixels = px(30.);

/// What one tab shows, copied out of the hub.
struct TabFacts {
    id: String,
    project: String,
    title: String,
    phase: RowPhase,
}

/// The tab list after `thread_id` closes, and the thread to show next when it was the shown one.
pub(crate) fn after_close(tabs: &[String], thread_id: &str) -> (Vec<String>, Option<String>) {
    let Some(position) = tabs.iter().position(|tab| tab == thread_id) else { return (tabs.to_vec(), None) };
    let mut left = tabs.to_vec();
    left.remove(position);
    let next = left.get(position).or_else(|| position.checked_sub(1).and_then(|before| left.get(before))).cloned();
    (left, next)
}

impl MmwmWindow {
    /// Adds the thread's tab (after the others) when it has none.
    pub(crate) fn remember_tab(&mut self, thread_id: &str) {
        if !self.tabs.iter().any(|tab| tab == thread_id) {
            self.tabs.push(thread_id.to_string());
        }
    }

    pub(crate) fn close_tab(&mut self, thread_id: String, window: &mut Window, cx: &mut Context<Self>) {
        let (left, next) = after_close(&self.tabs, &thread_id);
        self.tabs = left;
        if self.page().thread_id() == Some(thread_id.as_str()) {
            match next {
                Some(next) => self.open_thread(next, window, cx),
                None => self.go_to(Page::Home, window, cx),
            }
        }
        cx.notify();
    }

    /// Ctrl+1..9: the tab at that place, the last one for 9 (like a browser).
    pub(crate) fn select_tab(&mut self, number: usize, window: &mut Window, cx: &mut Context<Self>) {
        let index = if number == 9 { self.tabs.len().saturating_sub(1) } else { number.saturating_sub(1) };
        if let Some(thread_id) = self.tabs.get(index).cloned() {
            self.open_thread(thread_id, window, cx);
        }
    }

    fn tab_facts(&self) -> Vec<TabFacts> {
        let hub = self.hub.read();
        self.tabs
            .iter()
            .filter_map(|thread_id| {
                let thread = hub.thread(thread_id)?;
                let project = self.snapshot.thread_row(thread_id).map(|row| row.project_name.clone()).unwrap_or_else(|| crate::data::projects::project_name(&hub, &thread.cwd));
                Some(TabFacts { id: thread.id.clone(), project, title: crate::data::projects::thread_title(thread), phase: row_phase(thread) })
            })
            .collect()
    }

    pub(crate) fn render_tabs(&mut self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let shown = self.page().thread_id().map(String::from);
        let page_label = match self.page() {
            Page::NeedsYou => Some("Needs you"),
            Page::History => Some("History"),
            Page::Home | Page::Thread(_) => None,
        };
        let tabs: Vec<AnyElement> = self.tab_facts().into_iter().enumerate().map(|(index, facts)| self.render_tab(index, facts, shown.as_deref(), cx)).collect();
        h_flex()
            .id("mmwm-tabs")
            .flex_1()
            .min_w_0()
            .h_full()
            .pl(px(8.))
            .gap(px(2.))
            .items_center()
            .overflow_x_scroll()
            .children(page_label.map(|label| div().flex_none().px(px(8.)).font_weight(FontWeight::MEDIUM).text_color(look::ink(cx)).child(label)))
            .children(tabs)
    }

    fn render_tab(&self, index: usize, facts: TabFacts, shown: Option<&str>, cx: &mut Context<Self>) -> AnyElement {
        let active = shown == Some(facts.id.as_str());
        let unread = !active && self.is_unread(&facts.id);
        let hover = look::hover_fill(cx);
        let (muted, ink, faint, card, edge) = (look::muted(cx), look::ink(cx), look::faint(cx), look::card_bg(cx), look::hairline(cx));
        let (open_id, close_id) = (facts.id.clone(), facts.id.clone());
        let close = div()
            .id(SharedString::from(format!("mmwm-tab-close-{}", facts.id)))
            .size(px(18.))
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .when(!active, |close| close.invisible().group_hover("mmwm-tab", |style| style.visible()))
            .hover(move |style| style.bg(hover))
            .child(ui::mirai_icon("close").size(px(11.)).text_color(look::muted(cx)))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_click(cx.listener(move |this, _, window, cx| {
                cx.stop_propagation();
                this.close_tab(close_id.clone(), window, cx);
            }));
        let shortcut = (index < 8).then(|| format!("Ctrl+{}", index + 1));
        h_flex()
            .id(SharedString::from(format!("mmwm-tab-{}", facts.id)))
            .group("mmwm-tab")
            .flex_shrink(1.)
            .min_w(px(90.))
            .max_w(TAB_MAX_WIDTH)
            .h(TAB_HEIGHT)
            .pl(px(10.))
            .pr(px(4.))
            .gap(px(7.))
            .items_center()
            .cursor_pointer()
            .text_size(px(12.5))
            .when(active, |tab| tab.bg(card).border_1().border_color(edge).text_color(ink))
            .when(!active, move |tab| tab.text_color(muted).hover(move |style| style.bg(hover)))
            .child(div().flex_none().child(status_ring(&format!("tab-{}", facts.id), facts.phase, cx)))
            .child(div().flex_none().max_w(px(80.)).truncate().text_color(faint).child(facts.project))
            .child(div().flex_1().min_w_0().truncate().when(active, |title| title.font_weight(FontWeight::MEDIUM)).when(unread, |title| title.font_weight(FontWeight::SEMIBOLD).text_color(ink)).child(facts.title))
            .when(unread, |tab| tab.child(unread_dot(cx)))
            .child(close)
            .when_some(shortcut, |tab, shortcut| tab.tooltip(move |window, cx| gpui_kit::component::tooltip::Tooltip::new(shortcut.clone()).build(window, cx)))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_mouse_down(MouseButton::Middle, cx.listener({
                let id = facts.id.clone();
                move |this, _, window, cx| this.close_tab(id.clone(), window, cx)
            }))
            .on_click(cx.listener(move |this, _, window, cx| this.open_thread(open_id.clone(), window, cx)))
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::after_close;

    fn tabs() -> Vec<String> {
        vec!["a".into(), "b".into(), "c".into()]
    }

    #[::core::prelude::v1::test]
    fn closing_moves_to_the_next_tab_or_the_one_before() {
        assert_eq!(after_close(&tabs(), "b"), (vec!["a".into(), "c".into()], Some("c".into())));
        assert_eq!(after_close(&tabs(), "c"), (vec!["a".into(), "b".into()], Some("b".into())));
        assert_eq!(after_close(&["a".to_string()], "a"), (Vec::new(), None));
        assert_eq!(after_close(&tabs(), "x"), (tabs(), None));
    }
}
