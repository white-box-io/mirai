//! The left sidebar: cards the user picks (Panels…), reorders and collapses; the choice is saved in the prefs.

mod card;
mod list_cards;
pub(crate) mod panels;
mod tables_card;

use crate::database::prelude::*;
use office::db_prefs::PanelPref;
use panels::{PANEL_CATALOG, move_panel, move_panel_onto};

const SIDEBAR_WIDTH: Pixels = px(288.);

impl MiraiWindow {
    pub(crate) fn db_render_sidebar(&mut self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let line = ::theme::palette(cx).line;
        let shown: Vec<PanelPref> = self.mysql.page.prefs.panels.iter().filter(|panel| panel.shown).cloned().collect();
        let mut cards = v_flex().gap_2().p_2();
        for (position, panel) in shown.iter().enumerate() {
            cards = cards.child(self.render_panel_card(panel, position, cx));
        }
        v_flex()
            .w(SIDEBAR_WIDTH)
            .flex_none()
            .h_full()
            .border_r_1()
            .border_color(line)
            .child(h_flex().h(::theme::sizes::TAB_BAR_HEIGHT).px_2().flex_none().items_center().border_b_1().border_color(line).child(self.render_panel_picker(cx)))
            .child(div().id("db-sidebar-cards").flex_1().min_h_0().overflow_y_scrollbar().child(cards))
    }

    fn render_panel_picker(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let view = cx.entity();
        let panels = self.mysql.page.prefs.panels.clone();
        Button::new("db-panels").ghost().icon(ui::mirai_icon("layout")).label("Panels…").dropdown_menu(move |menu, _, _| {
            let mut menu = menu;
            for (id, title, _) in PANEL_CATALOG {
                let shown = panels.iter().any(|panel| panel.id == id && panel.shown);
                let view = view.clone();
                menu = menu.item(PopupMenuItem::new(title).checked(shown).on_click(move |_, _, cx| view.update(cx, |this, cx| this.set_panel_shown(id, !shown, cx))));
            }
            menu
        })
    }

    fn change_panel(&mut self, id: &str, change: impl FnOnce(&mut PanelPref), cx: &mut Context<Self>) {
        if let Some(panel) = self.mysql.page.prefs.panels.iter_mut().find(|panel| panel.id == id) {
            change(panel);
        }
        self.mysql.page.save_prefs();
        cx.notify();
    }

    pub(crate) fn toggle_panel_open(&mut self, id: &str, cx: &mut Context<Self>) {
        self.change_panel(id, |panel| panel.open = !panel.open, cx);
    }

    pub(crate) fn set_panel_shown(&mut self, id: &str, shown: bool, cx: &mut Context<Self>) {
        self.change_panel(id, |panel| panel.shown = shown, cx);
    }

    pub(crate) fn drop_panel_card(&mut self, from_shown: usize, target_id: &str, cx: &mut Context<Self>) {
        move_panel_onto(&mut self.mysql.page.prefs.panels, from_shown, target_id);
        self.mysql.page.save_prefs();
        cx.notify();
    }

    pub(crate) fn move_panel_card(&mut self, id: &str, step: isize, cx: &mut Context<Self>) {
        move_panel(&mut self.mysql.page.prefs.panels, id, step);
        self.mysql.page.save_prefs();
        cx.notify();
    }
}
