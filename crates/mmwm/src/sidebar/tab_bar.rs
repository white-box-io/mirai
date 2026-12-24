//! Projects, Running and Archived with their counts; an ink line sits under the shown one.

use gpui_kit::component::h_flex;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::SidebarTab;
use crate::MmwmWindow;
use crate::kit::{Sound, play};
use crate::look;

const BAR_HEIGHT: Pixels = px(36.);
const TABS: [(SidebarTab, &str); 3] = [(SidebarTab::Projects, "Projects"), (SidebarTab::Running, "Running"), (SidebarTab::Archived, "Archived")];

impl MmwmWindow {
    pub(super) fn render_tab_bar(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let counts = self.snapshot.tab_counts();
        let tabs: Vec<AnyElement> = TABS.iter().zip(counts).map(|(&(tab, label), count)| self.render_sidebar_tab(tab, label, count, cx)).collect();
        h_flex().flex_none().h(BAR_HEIGHT).mt(px(8.)).px(px(16.)).gap(px(14.)).items_stretch().border_b_1().border_color(look::hairline(cx)).children(tabs)
    }

    fn render_sidebar_tab(&self, tab: SidebarTab, label: &'static str, count: usize, cx: &mut Context<Self>) -> AnyElement {
        let active = self.sidebar.tab == tab;
        let ink = look::ink(cx);
        let underline = active.then(|| div().absolute().left_0().right_0().bottom(px(-1.)).h(px(2.)).bg(ink));
        h_flex()
            .id(label)
            .relative()
            .gap(px(5.))
            .items_center()
            .cursor_pointer()
            .font_weight(FontWeight::MEDIUM)
            .text_color(if active { ink } else { look::muted(cx) })
            .when(!active, move |line| line.hover(move |style| style.text_color(ink)))
            .child(label)
            .children((count > 0).then(|| look::number(count.to_string(), look::muted(cx), cx)))
            .children(underline)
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
