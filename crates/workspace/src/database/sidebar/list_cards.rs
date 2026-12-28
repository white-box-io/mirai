use super::card::card_note;
use crate::database::prelude::*;
use crate::database::templates::menu::first_line;

const HISTORY_SHOWN: usize = 8;

fn line_button(id: SharedString, hover: Hsla) -> Stateful<Div> {
    h_flex().id(id).min_h(theme::sizes::ROW_HEIGHT).px_2().gap_2().items_center().rounded(ui::kit::tokens::radius_md()).cursor_pointer().hover(move |style| style.bg(hover))
}

impl MiraiWindow {
    pub(crate) fn render_templates_card(&mut self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let palette = ::theme::palette(cx);
        let mut list = v_flex().p_1();
        if self.mysql.page.templates.is_empty() {
            list = list.child(card_note("No templates. Save a query as a template from the Templates menu.", cx));
        }
        for template in self.mysql.page.templates.clone() {
            let id = SharedString::from(format!("db-template-card-{}", template.id));
            let key = template.key.map(|key| key.to_string()).unwrap_or_default();
            let name = template.name.clone();
            list = list.child(
                line_button(id, palette.hover)
                    .child(div().flex_1().min_w_0().truncate().text_size(ui::kit::tokens::text_ui(cx)).child(name))
                    .child(div().text_size(ui::kit::tokens::text_ui_sm(cx)).text_color(palette.text_muted).child(key))
                    .on_click(cx.listener(move |this, _, window, cx| this.use_template(template.clone(), window, cx))),
            );
        }
        list.child(div().p_1().child(Button::new("db-manage-templates").ghost().label("Manage templates…").on_click(cx.listener(|this, _, window, cx| this.open_manage_templates(window, cx)))))
    }

    pub(crate) fn render_history_card(&mut self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let palette = ::theme::palette(cx);
        let recent: Vec<office::mysql::QueryLogEntry> = office::mysql::query_log().into_iter().take(HISTORY_SHOWN).collect();
        let mut list = v_flex().p_1();
        if recent.is_empty() {
            list = list.child(card_note("No queries yet this session.", cx));
        }
        for entry in recent {
            let sql = entry.sql.clone();
            list = list.child(
                line_button(SharedString::from(format!("db-history-{}", entry.id)), palette.hover)
                    .child(div().flex_1().min_w_0().truncate().font_family(::theme::CODE_FONT).text_size(ui::kit::tokens::text_ui_sm(cx)).child(first_line(&entry.sql)))
                    .on_click(cx.listener(move |this, _, window, cx| this.open_query_tab(sql.clone(), false, window, cx))),
            );
        }
        list
    }

    pub(crate) fn render_pinned_card(&mut self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let pinned = self.mysql.page.prefs.pinned_tables.clone();
        let mut list = v_flex().p_1();
        if pinned.is_empty() {
            list = list.child(card_note("Right-click a table and choose Pin table.", cx));
        }
        for name in &pinned {
            list = list.child(self.render_table_row(name, cx));
        }
        list
    }

    pub(crate) fn render_columns_card(&mut self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let palette = ::theme::palette(cx);
        let Some(table) = self.mysql.table.clone() else { return card_note("Open a table to see its columns.", cx).into_any_element() };
        let mut list = v_flex().p_1().child(div().px_2().pb_1().text_size(ui::kit::tokens::text_ui_sm(cx)).text_color(palette.text_muted).child(format!("{table} · {} columns", self.mysql.columns.len())));
        for column in &self.mysql.columns {
            list = list.child(
                h_flex()
                    .min_h(theme::sizes::ROW_HEIGHT)
                    .px_2()
                    .gap_2()
                    .items_center()
                    .text_size(ui::kit::tokens::text_ui(cx))
                    .child(div().flex_1().min_w_0().truncate().child(column.name.clone()))
                    .child(div().text_size(ui::kit::tokens::text_ui_sm(cx)).text_color(palette.text_muted).font_family(::theme::CODE_FONT).child(column.column_type.clone())),
            );
        }
        list.into_any_element()
    }

    pub(crate) fn render_activity_card(&mut self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let count = office::mysql::query_log().len();
        v_flex().child(card_note(&format!("{count} queries this session."), cx)).child(
            div().px_2().pb_2().child(Button::new("db-activity-card-open").outline().label("Open Activity").on_click(cx.listener(|this, _, _, cx| this.open_singleton_tab(DatabaseTab::Activity, cx)))),
        )
    }
}
