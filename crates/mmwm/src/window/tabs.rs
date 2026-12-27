//! Open threads as v2 tabs in the title bar, so work on several projects is one click (or Ctrl+1..9) away. The
//! shown tab is raised. Closing it moves to its neighbour, or Home when none is left.

use gpui_kit::component::ActiveTheme as _;
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use ui::kit::shell::tabs::{close_button, close_slot, raised_tab_fill, tab_label, tab_shell, tab_strip_row};

use super::MmwmWindow;
use super::nav::Page;
use crate::data::snapshot::TabData;
use crate::kit::{Sound, icon_button, play, status_ring};
use crate::look;

const TAB_WIDTH: Pixels = px(208.);
const TAB_MIN_WIDTH: Pixels = px(96.);
const TAB_GROUP: &str = "mmwm-tab";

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
        play(Sound::PanelClose);
        let (left, next) = after_close(&self.tabs, &thread_id);
        self.tabs = left;
        if self.page().thread_id() == Some(thread_id.as_str()) {
            match next {
                Some(next) => self.open_thread(next, window, cx),
                None => self.go_to(Page::Home, window, cx),
            }
            return;
        }
        self.refresh_from_hub(cx);
        self.save_layout(cx);
    }

    /// Ctrl+1..9: the tab at that place, the last one for 9 (like a browser).
    pub(crate) fn select_tab(&mut self, number: usize, window: &mut Window, cx: &mut Context<Self>) {
        let index = if number == 9 { self.tabs.len().saturating_sub(1) } else { number.saturating_sub(1) };
        if let Some(thread_id) = self.tabs.get(index).cloned() {
            play(Sound::TabSwitch);
            self.open_thread(thread_id, window, cx);
        }
    }

    pub(super) fn render_tabs(&mut self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let shown = self.page().thread_id().map(String::from);
        let tabs: Vec<AnyElement> = self.snapshot.tabs.iter().enumerate().map(|(index, tab)| self.render_tab(index, tab, shown.as_deref() == Some(tab.id.as_str()), cx)).collect();
        let new_tab = icon_button("mmwm-new-tab", "plus", "New thread  Ctrl N", 28., cx)
            .ml(px(4.))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_click(cx.listener(|this, _, window, cx| this.start_new_thread(None, window, cx)));
        tab_strip_row("mmwm-tabs").children(tabs).child(new_tab)
    }

    fn render_tab(&self, index: usize, tab: &TabData, active: bool, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let (open_id, close_id, middle_id) = (tab.id.clone(), tab.id.clone(), tab.id.clone());
        let view = cx.entity();
        let close = close_button(
            SharedString::from(format!("mmwm-tab-close-{}", tab.id)),
            "Close  Ctrl W",
            &theme,
            Box::new(move |window, cx| view.update(cx, |this, cx| this.close_tab(close_id.clone(), window, cx))),
        );
        let title = tab.title.clone();
        let tip = if index < 9 { format!("{title}  Ctrl {}", index + 1) } else { title.clone() };
        let shell = tab_shell(format!("mmwm-tab-{}", tab.id), active, &theme);
        let shell = if active { raised_tab_fill(shell, cx) } else { shell };
        shell
            .group(TAB_GROUP)
            .flex_shrink(1.)
            .min_w(TAB_MIN_WIDTH)
            .max_w(TAB_WIDTH)
            .child(status_ring(tab.phase, self.frame, cx))
            .child(tab_label(title, false).flex_1().when(tab.unread, |label| label.text_color(look::ink(cx)).font_weight(FontWeight::MEDIUM)))
            .child(close_slot(close, active, TAB_GROUP.into(), &theme))
            .tooltip(move |window, cx| Tooltip::new(tip.clone()).build(window, cx))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_mouse_down(MouseButton::Middle, cx.listener(move |this, _, window, cx| this.close_tab(middle_id.clone(), window, cx)))
            .on_click(cx.listener(move |this, _, window, cx| {
                play(Sound::TabSwitch);
                this.open_thread(open_id.clone(), window, cx);
            }))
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
