use crate::database::prelude::*;
use ui::kit::shell::icon_button::small_icon_button;
use ui::kit::shell::tabs::{CloseTab, close_button, close_slot, tab_label, tab_row, tab_shell, tab_strip_row};

impl MiraiWindow {
    /// The second row: open tabs, "+", and the Compare / Pull / Activity shortcuts.
    pub(crate) fn render_tab_row(&mut self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let page = &self.mysql.page;
        let can_close = page.tabs.len() > 1;
        let tabs: Vec<AnyElement> = page.tabs.iter().enumerate().map(|(index, slot)| self.render_tab(index, slot, index == page.active, can_close, cx).into_any_element()).collect();
        let active_tab = page.tabs.get(page.active).map(|slot| &slot.tab);
        let shortcut_selected = |tab: &DatabaseTab| active_tab.is_some_and(|active| active.same_kind(tab));
        let (compare_on, pull_on, activity_on) = (shortcut_selected(&DatabaseTab::Compare), shortcut_selected(&DatabaseTab::Pull), shortcut_selected(&DatabaseTab::Activity));
        tab_row(cx)
            .child(tab_strip_row("db-tabs").children(tabs))
            .child(
                small_icon_button("db-new-query", "plus", cx).tooltip("New query tab").on_click(cx.listener(|this, _, window, cx| this.open_query_tab(String::new(), false, window, cx))),
            )
            .child(
                h_flex()
                    .gap_1()
                    .flex_none()
                    .child(Button::new("db-open-compare").ghost().h(px(26.)).icon(ui::mirai_icon("compare")).label("Compare").selected(compare_on).on_click(cx.listener(|this, _, _, cx| this.open_singleton_tab(DatabaseTab::Compare, cx))))
                    .child(Button::new("db-open-pull").ghost().h(px(26.)).icon(ui::mirai_icon("download")).label("Pull to local").selected(pull_on).on_click(cx.listener(|this, _, _, cx| this.open_singleton_tab(DatabaseTab::Pull, cx))))
                    .child(Button::new("db-open-activity").ghost().h(px(26.)).icon(ui::mirai_icon("clock")).label("Activity").selected(activity_on).on_click(cx.listener(|this, _, _, cx| this.open_singleton_tab(DatabaseTab::Activity, cx)))),
            )
    }

    fn render_tab(&self, index: usize, slot: &OpenTab, active: bool, can_close: bool, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let group = SharedString::from(format!("db-tab-{index}"));
        let close = can_close.then(|| {
            let view = cx.entity();
            let close_tab: CloseTab = Box::new(move |_, cx| view.update(cx, |this, cx| this.close_tab(index, cx)));
            close_slot(close_button(("db-tab-close", index), "Close tab", cx.theme(), close_tab), active, group.clone(), cx.theme())
        });
        tab_shell(group.clone(), active, cx.theme())
            .group(group)
            .child(ui::mirai_icon(slot.tab.icon_name()).small())
            .child(tab_label(slot.tab.label(), false))
            .children(close)
            .on_click(cx.listener(move |this, _, _, cx| this.activate_tab(index, cx)))
    }
}
