use super::panels::{panel_icon, panel_title};
use crate::database::prelude::*;
use office::db_prefs::PanelPref;
use ui::kit::shell::icon_button::small_icon_button;

pub(super) const CARD_STRIP: &str = "db-sidebar-cards";

impl MiraiWindow {
    /// One collapsible card: header (chevron, icon, title, ⋯ menu) and, when open, its body.
    pub(crate) fn render_panel_card(&mut self, panel: &PanelPref, position: usize, cx: &mut Context<Self>) -> AnyElement {
        let palette = ::theme::palette(cx);
        let id = panel.id.clone();
        let toggle_id = id.clone();
        let drop_id = id.clone();
        let chevron = if panel.open { "chevron-down" } else { "chevron-right" };
        let title_part = h_flex()
            .id(SharedString::from(format!("db-panel-head-{id}")))
            .flex_1()
            .min_w_0()
            .h_full()
            .gap_2()
            .items_center()
            .cursor_pointer()
            .child(ui::mirai_icon(chevron).small().text_color(palette.text_muted))
            .child(ui::mirai_icon(panel_icon(&id)).small())
            .child(div().truncate().text_size(ui::kit::tokens::text_ui(cx)).font_weight(FontWeight::MEDIUM).child(panel_title(&id)))
            .on_click(cx.listener(move |this, _, _, cx| this.toggle_panel_open(&toggle_id, cx)));
        let title_part = ui::draggable_tab(title_part, CARD_STRIP, position, panel_title(&id));
        let header = h_flex().h(px(32.)).pl_2().pr_1().items_center().child(title_part).child(self.render_panel_menu(&id, cx));
        let body = panel.open.then(|| self.render_panel_body(&id, cx));
        v_flex()
            .w_full()
            .on_drop(cx.listener(move |this, dragged: &ui::DraggedTab, _, cx| {
                if dragged.strip == CARD_STRIP {
                    this.drop_panel_card(dragged.index, &drop_id, cx);
                }
            }))
            // Flat sections split by a hairline, like every v2 panel (no boxed cards).
            .border_b_1()
            .border_color(palette.line)
            .child(header)
            .when_some(body, |card, body| card.child(ui::motion::row_enter(div().pb_1().child(body), SharedString::from(format!("db-panel-body-{id}")))))
            .into_any_element()
    }

    fn render_panel_menu(&self, id: &str, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let view = cx.entity();
        let id = id.to_string();
        small_icon_button(SharedString::from(format!("db-panel-menu-{id}")), "more", cx).tooltip("Card options").dropdown_menu(move |menu, _, _| {
            let (up_view, down_view, hide_view) = (view.clone(), view.clone(), view.clone());
            let (up_id, down_id, hide_id) = (id.clone(), id.clone(), id.clone());
            menu.item(PopupMenuItem::new("Move up").on_click(move |_, _, cx| up_view.update(cx, |this, cx| this.move_panel_card(&up_id, -1, cx))))
                .item(PopupMenuItem::new("Move down").on_click(move |_, _, cx| down_view.update(cx, |this, cx| this.move_panel_card(&down_id, 1, cx))))
                .separator()
                .item(PopupMenuItem::new("Hide card").on_click(move |_, _, cx| hide_view.update(cx, |this, cx| this.set_panel_shown(&hide_id, false, cx))))
        })
    }

    fn render_panel_body(&mut self, id: &str, cx: &mut Context<Self>) -> AnyElement {
        match id {
            "tables" => self.render_tables_card(cx).into_any_element(),
            "templates" => self.render_templates_card(cx).into_any_element(),
            "history" => self.render_history_card(cx).into_any_element(),
            "pinned" => self.render_pinned_card(cx).into_any_element(),
            "columns" => self.render_columns_card(cx).into_any_element(),
            "activity" => self.render_activity_card(cx).into_any_element(),
            _ => card_note("Nothing saved yet.", cx).into_any_element(),
        }
    }
}

pub(crate) fn card_note(text: &str, cx: &App) -> Div {
    div().p_2().text_size(ui::kit::tokens::text_ui_sm(cx)).text_color(::theme::palette(cx).text_muted).child(text.to_string())
}
