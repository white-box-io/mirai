use crate::database::prelude::*;

const TAB_LABEL_MAX_WIDTH: Pixels = px(180.);

impl MiraiWindow {
    /// The second row: open tabs, "+", and the Compare / Pull / Activity shortcuts.
    pub(crate) fn render_tab_row(&mut self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme().clone();
        let page = &self.mysql.page;
        let can_close = page.tabs.len() > 1;
        let tabs: Vec<AnyElement> = page.tabs.iter().enumerate().map(|(index, slot)| self.render_tab(index, slot, index == page.active, can_close, cx).into_any_element()).collect();
        let active_tab = page.tabs.get(page.active).map(|slot| &slot.tab);
        let shortcut_selected = |tab: &DatabaseTab| active_tab.is_some_and(|active| active.same_kind(tab));
        let (compare_on, pull_on, activity_on) = (shortcut_selected(&DatabaseTab::Compare), shortcut_selected(&DatabaseTab::Pull), shortcut_selected(&DatabaseTab::Activity));
        h_flex()
            .h(px(36.))
            .w_full()
            .flex_none()
            .items_center()
            .border_b_1()
            .border_color(theme.border)
            .child(h_flex().id("db-tabs").flex_1().min_w_0().h_full().overflow_x_scroll().children(tabs))
            .child(
                Button::new("db-new-query").ghost().with_size(ui::ICON_BUTTON).icon(ui::mirai_icon("plus")).tooltip("New query tab").on_click(cx.listener(|this, _, window, cx| this.open_query_tab(String::new(), false, window, cx))),
            )
            .child(
                h_flex()
                    .gap_1()
                    .px_2()
                    .flex_none()
                    .child(Button::new("db-open-compare").ghost().icon(ui::mirai_icon("compare")).label("Compare").selected(compare_on).on_click(cx.listener(|this, _, _, cx| this.open_singleton_tab(DatabaseTab::Compare, cx))))
                    .child(Button::new("db-open-pull").ghost().icon(ui::mirai_icon("download")).label("Pull to local").selected(pull_on).on_click(cx.listener(|this, _, _, cx| this.open_singleton_tab(DatabaseTab::Pull, cx))))
                    .child(Button::new("db-open-activity").ghost().icon(ui::mirai_icon("clock")).label("Activity").selected(activity_on).on_click(cx.listener(|this, _, _, cx| this.open_singleton_tab(DatabaseTab::Activity, cx)))),
            )
    }

    fn render_tab(&self, index: usize, slot: &OpenTab, active: bool, can_close: bool, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme().clone();
        h_flex()
            .id(("db-tab", index))
            .h_full()
            .flex_none()
            .pl_3()
            .gap_2()
            .items_center()
            .text_sm()
            .cursor_pointer()
            .border_r_1()
            .border_color(theme.border)
            .when(active, |tab| tab.bg(theme.list_active).text_color(theme.foreground))
            .when(!active, |tab| tab.text_color(theme.muted_foreground).hover(|style| style.bg(theme.list_hover)))
            .child(ui::mirai_icon(slot.tab.icon_name()).small())
            .child(div().min_w_0().max_w(TAB_LABEL_MAX_WIDTH).truncate().child(slot.tab.label()))
            .child(div().w(ui::ICON_BUTTON).h(ui::ICON_BUTTON).when(can_close, |slot| {
                slot.child(Button::new(("db-tab-close", index)).ghost().with_size(ui::ICON_BUTTON).icon(ui::mirai_icon("close")).tooltip("Close tab").on_click(cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    this.close_tab(index, cx);
                })))
            }))
            .on_click(cx.listener(move |this, _, _, cx| this.activate_tab(index, cx)))
    }
}
