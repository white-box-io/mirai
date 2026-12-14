use crate::database::prelude::*;
use crate::database::templates::menu::templates_menu;

impl MiraiWindow {
    /// A Query tab: the SQL box, the toolbar, and the result of the last run.
    pub(crate) fn render_query(&mut self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let filter = self.mysql.result_search.read(cx).value().to_string();
        if let Some(result) = self.mysql.grid.as_mut() {
            result.apply_filter(&filter);
        }
        let run_on_shortcut = cx.listener(|this, event: &KeyDownEvent, _, cx| {
            if event.keystroke.key == "enter" && event.keystroke.modifiers.secondary(cx) {
                cx.stop_propagation();
                this.run_query(false, cx);
            }
        });
        v_flex()
            .gap_3()
            .child(div().on_key_down(run_on_shortcut).child(Textarea::new(&self.mysql.sql)))
            .child(self.render_query_toolbar(cx))
            .when(self.mysql.grid.is_some(), |page| page.child(self.render_result(cx)))
    }

    fn format_query_text(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let formatted = super::format::format_sql(self.mysql.sql.read(cx).value().as_ref());
        self.mysql.sql.update(cx, |input, cx| input.set_value(formatted, window, cx));
    }

    fn render_query_toolbar(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let busy = self.mysql.tool_busy;
        let view = cx.entity();
        let templates = self.mysql.page.templates.clone();
        h_flex()
            .gap_2()
            .items_center()
            .child(Button::new("db-run").primary().icon(ui::mirai_icon("play")).label("Run").tooltip("Ctrl+Enter").disabled(busy).on_click(cx.listener(|this, _, _, cx| this.run_query(false, cx))))
            .child(Button::new("db-explain").outline().label("Explain").disabled(busy).on_click(cx.listener(|this, _, _, cx| this.run_query(true, cx))))
            .child(Button::new("db-format").outline().label("Format").tooltip("Uppercase keywords, one clause per line").on_click(cx.listener(|this, _, window, cx| this.format_query_text(window, cx))))
            .child(
                Button::new("db-templates")
                    .outline()
                    .icon(ui::mirai_icon("book"))
                    .label("Templates")
                    .dropdown_caret(true)
                    .dropdown_menu(move |menu, _, _| templates_menu(menu, &view, &templates)),
            )
    }
}
