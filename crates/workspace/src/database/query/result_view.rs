use crate::database::prelude::*;
use ui::kit::shell::tabs::small_tab_shell;

fn stats_text(result: &QueryResult, loading: bool) -> String {
    let rows_on_page = result.shown.len();
    let mut text = match (result.total, result.total_pages()) {
        (Some(total), Some(pages)) => format!("{total} rows · page {} of {pages} · {} ms", result.page + 1, result.grid.millis),
        _ => format!("{rows_on_page} rows · page {} · {} ms", result.page + 1, result.grid.millis),
    };
    if result.shown.len() != result.grid.rows.len() {
        text.push_str(&format!(" · {rows_on_page} match the search"));
    }
    if loading {
        text.push_str(" · loading…");
    }
    text
}

impl MiraiWindow {
    /// The Query result: search, stats and Columns button, sub-tabs, then the grid with its footer.
    pub(crate) fn render_result(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let Some(result) = self.mysql.grid.as_ref() else { return div().into_any_element() };
        let tab = result.tab;
        let body = match tab {
            ResultTab::Results => v_flex().gap_2().child(self.render_result_grid(result, cx)).child(self.render_result_footer(result, cx)).into_any_element(),
            _ => self.render_result_subtab(tab, result, cx),
        };
        v_flex().gap_2().child(self.render_result_toolbar(result, cx)).child(self.render_result_tabs(tab, cx)).child(body).into_any_element()
    }

    fn render_result_toolbar(&self, result: &QueryResult, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let muted = ::theme::palette(cx).text_muted;
        let columns_label = format!("Columns {} / {}", result.visible.len(), result.grid.columns.len());
        h_flex()
            .gap_2()
            .flex_wrap()
            .items_center()
            .child(div().w(px(280.)).child(Input::new(&self.mysql.result_search).cleanable(true)))
            .when(self.mysql.tool_busy, |row| row.child(ui::spinner(muted)))
            .child(div().text_size(ui::kit::tokens::text_ui_sm(cx)).text_color(muted).child(stats_text(result, self.mysql.tool_busy)))
            .child(div().flex_1())
            .child(Button::new("db-columns").outline().icon(ui::mirai_icon("layout")).label(columns_label).tooltip("Choose and order the columns").on_click(cx.listener(|this, _, _, cx| this.open_columns_drawer(cx))))
    }

    fn render_result_tabs(&self, active: ResultTab, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let border = ::theme::palette(cx).line;
        let tabs: Vec<_> = ResultTab::ALL.into_iter().map(|tab| {
            let id = SharedString::from(format!("db-result-tab-{}", tab.label()));
            small_tab_shell(id, tab == active, cx).child(tab.label()).on_click(cx.listener(move |this, _, _, cx| {
                if let Some(result) = this.mysql.grid.as_mut() {
                    result.tab = tab;
                }
                cx.notify();
            }))
        }).collect();
        h_flex().gap(px(2.)).pb(px(4.)).flex_wrap().border_b_1().border_color(border).children(tabs)
    }
}
