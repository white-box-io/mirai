//! Projects, Running and Archived with their counts, as v2 tabs; the shown one is raised.

use gpui_kit::*;
use ui::kit::shell::tabs::tab_row;

use super::SidebarTab;
use crate::MmwmWindow;
use crate::kit::{Sound, play, segment};
use crate::look;

const TABS: [(SidebarTab, &str); 3] = [(SidebarTab::Projects, "Projects"), (SidebarTab::Running, "Running"), (SidebarTab::Archived, "Archived")];

impl MmwmWindow {
    pub(super) fn render_tab_bar(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let counts = self.snapshot.tab_counts();
        let tabs: Vec<AnyElement> = TABS.iter().zip(counts).map(|(&(tab, label), count)| self.render_sidebar_tab(tab, label, count, cx)).collect();
        // The three tabs share the sidebar's width, so a narrow sidebar never pushes Archived past its edge.
        tab_row(cx).mt(px(4.)).w_full().min_w_0().overflow_hidden().children(tabs)
    }

    fn render_sidebar_tab(&self, tab: SidebarTab, label: &'static str, count: usize, cx: &mut Context<Self>) -> AnyElement {
        segment(label, label, self.sidebar.tab == tab, cx)
            .flex_1()
            .min_w_0()
            .px(px(6.))
            .justify_center()
            .overflow_hidden()
            .whitespace_nowrap()
            .children((count > 0).then(|| look::number(count.to_string(), look::muted(cx), cx)))
            .on_click(cx.listener(move |this, _, _, cx| this.show_sidebar_tab(tab, cx)))
            .into_any_element()
    }

    pub(super) fn show_sidebar_tab(&mut self, tab: SidebarTab, cx: &mut Context<Self>) {
        if self.sidebar.tab == tab {
            return;
        }
        play(Sound::TabSwitch);
        self.sidebar.tab = tab;
        self.save_layout(cx);
        cx.notify();
    }
}
