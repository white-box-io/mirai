use crate::database::prelude::*;

impl MiraiWindow {
    pub(crate) fn render_table_list(&self, tables: &[String], checkable: bool, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme().clone();
        let query = self.mysql.table_search.read(cx).value().trim().to_lowercase();
        let shown: Vec<&String> = tables.iter().filter(|table| query.is_empty() || table.to_lowercase().contains(&query)).collect();
        let shown_names: Vec<String> = shown.iter().map(|table| (*table).clone()).collect();
        let picked_count = self.mysql.picked.len();
        let select_bar = h_flex()
            .px_2()
            .py_1()
            .gap_1()
            .items_center()
            .border_b_1()
            .border_color(theme.border)
            .child(div().flex_1().text_xs().text_color(theme.muted_foreground).child(format!("{picked_count} of {} picked", tables.len())))
            .child(Button::new("db-select-all").ghost().label(if query.is_empty() { "Select all" } else { "Select shown" }).on_click(cx.listener(move |this, _, _, cx| {
                this.mysql.picked.extend(shown_names.iter().cloned());
                cx.notify();
            })))
            .child(Button::new("db-select-none").ghost().label("Clear").disabled(picked_count == 0).on_click(cx.listener(|this, _, _, cx| {
                this.mysql.picked.clear();
                cx.notify();
            })));
        let mut list = v_flex().id("db-tables").w_full().max_h(px(480.)).overflow_y_scrollbar().p_1();
        if self.mysql.main.loading_tables {
            list = list.child(h_flex().p_2().gap_2().items_center().text_xs().text_color(theme.muted_foreground).child(ui::spinner(theme.muted_foreground)).child("Loading tables…"));
        } else if tables.is_empty() {
            list = list.child(div().p_2().text_xs().text_color(theme.muted_foreground).child("No tables. Pick a database."));
        } else if shown.is_empty() {
            list = list.child(div().p_2().text_xs().text_color(theme.muted_foreground).child("No table matches."));
        }
        for table in shown {
            let selected = if checkable { self.mysql.picked.contains(table) } else { self.mysql.table.as_deref() == Some(table.as_str()) };
            let name = table.clone();
            list = list.child(
                h_flex()
                    .id(SharedString::from(format!("db-table-{table}")))
                    .h(theme::sizes::ROW_HEIGHT)
                    .px_2()
                    .gap_2()
                    .items_center()
                    .rounded(theme.radius)
                    .text_sm()
                    .cursor_pointer()
                    .when(selected, |row| row.bg(theme.list_active))
                    .when(!selected, |row| row.hover(|style| style.bg(theme.list_hover)))
                    .when(checkable, |row| row.child((if selected { ui::mirai_icon("check-circle") } else { ui::mirai_icon("circle") }).small().text_color(if selected { theme.primary } else { theme.muted_foreground })))
                    .child(div().truncate().child(table.clone()))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if checkable {
                            if !this.mysql.picked.remove(&name) {
                                this.mysql.picked.insert(name.clone());
                            }
                            cx.notify();
                        } else {
                            this.open_table(name.clone(), cx);
                        }
                    })),
            );
        }
        v_flex()
            .w(px(240.))
            .flex_none()
            .rounded(theme.radius_lg)
            .border_1()
            .border_color(theme.border)
            .child(div().p_1().border_b_1().border_color(theme.border).child(Input::new(&self.mysql.table_search).appearance(false).cleanable(true)))
            .when(checkable && !tables.is_empty(), |column| column.child(select_bar))
            .child(list)
    }

}
