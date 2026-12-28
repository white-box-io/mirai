//! Columns drawer: pick, order and remember the columns the grid shows.

use crate::database::prelude::*;
use gpui_kit::component::checkbox::Checkbox;
use ui::kit::shell::icon_button::small_icon_button;

impl MiraiWindow {
    /// The prefs key of the table this tab shows, if any.
    fn remembered_columns_key(&self) -> Option<String> {
        let table = self.active_table_name()?;
        let connection = self.mysql.main.connection.as_deref()?;
        Some(office::db_prefs::table_key(connection, &self.mysql.main.database, &table))
    }

    /// Shown columns first (in their order), then the left-out ones.
    pub(crate) fn open_columns_drawer(&mut self, cx: &mut Context<Self>) {
        let Some(result) = self.mysql.grid.as_ref() else { return };
        let left_out = (0..result.grid.columns.len()).filter(|position| !result.visible.contains(position));
        let order: Vec<usize> = result.visible.iter().copied().chain(left_out).collect();
        let checked = result.visible.iter().copied().collect();
        let remember = self.remembered_columns_key().is_some_and(|key| self.mysql.page.prefs.table_columns.contains_key(&key));
        self.mysql.page.columns_draft = ColumnsDraft { order, checked, remember };
        self.mysql.page.drawer = DrawerContent::Columns;
        self.mysql.page.prefs.drawer_open = true;
        cx.notify();
    }

    fn edit_columns_draft(&mut self, change: impl FnOnce(&mut ColumnsDraft, usize), cx: &mut Context<Self>) {
        let column_count = self.mysql.grid.as_ref().map_or(0, |result| result.grid.columns.len());
        change(&mut self.mysql.page.columns_draft, column_count);
        cx.notify();
    }

    fn move_draft_column(&mut self, place: usize, up: bool, cx: &mut Context<Self>) {
        self.edit_columns_draft(
            |draft, _| {
                let other = if up { place.checked_sub(1) } else { Some(place + 1) };
                if let Some(other) = other.filter(|other| *other < draft.order.len()) {
                    draft.order.swap(place, other);
                }
            },
            cx,
        );
    }

    fn apply_columns(&mut self, cx: &mut Context<Self>) {
        let draft = &self.mysql.page.columns_draft;
        let chosen: Vec<usize> = draft.order.iter().copied().filter(|position| draft.checked.contains(position)).collect();
        let remember = draft.remember;
        let key = self.remembered_columns_key();
        let Some(result) = self.mysql.grid.as_mut() else { return };
        let chosen: Vec<usize> = chosen.into_iter().filter(|position| *position < result.grid.columns.len()).collect();
        if chosen.is_empty() {
            self.mysql.tool_output = "Tick at least one column.".into();
            cx.notify();
            return;
        }
        result.visible = chosen;
        let names = result.visible_names();
        if let (true, Some(key)) = (remember, key) {
            self.mysql.page.prefs.table_columns.insert(key, names);
            self.mysql.page.save_prefs();
        }
        cx.notify();
    }

    fn render_columns_actions(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        h_flex()
            .px_3()
            .gap_1()
            .flex_wrap()
            .child(Button::new("db-columns-all").ghost().label("Select all").on_click(cx.listener(|this, _, _, cx| this.edit_columns_draft(|draft, count| draft.checked = (0..count).collect(), cx))))
            .child(Button::new("db-columns-none").ghost().label("None").on_click(cx.listener(|this, _, _, cx| this.edit_columns_draft(|draft, _| draft.checked.clear(), cx))))
            .child(Button::new("db-columns-reset").ghost().label("Reset to default").on_click(cx.listener(|this, _, _, cx| {
                this.edit_columns_draft(
                    |draft, count| {
                        draft.order = (0..count).collect();
                        draft.checked = (0..count).collect();
                    },
                    cx,
                )
            })))
    }

    fn render_column_row(&self, place: usize, position: usize, name: &str, last_place: usize, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let palette = ::theme::palette(cx);
        let checked = self.mysql.page.columns_draft.checked.contains(&position);
        let tick = Checkbox::new(("db-column-tick", position)).checked(checked).on_click(cx.listener(move |this, _, _, cx| {
            this.edit_columns_draft(|draft, _| if !draft.checked.remove(&position) { draft.checked.insert(position); }, cx)
        }));
        h_flex()
            .h(px(32.))
            .px_3()
            .gap_2()
            .items_center()
            .child(tick)
            .child(div().flex_1().min_w_0().truncate().text_size(ui::kit::tokens::text_ui_sm(cx)).child(name.to_string()))
            .child(div().text_size(ui::kit::tokens::text_ui_sm(cx)).text_color(palette.text_muted).truncate().max_w(px(80.)).child(self.column_type_of(name)))
            .child(small_icon_button(("db-column-up", position), "arrow-up", cx).tooltip("Move up").disabled(place == 0).when(place == 0, |button| button.opacity(ui::kit::tokens::DISABLED_OPACITY)).on_click(cx.listener(move |this, _, _, cx| this.move_draft_column(place, true, cx))))
            .child(small_icon_button(("db-column-down", position), "arrow-down", cx).tooltip("Move down").disabled(place == last_place).when(place == last_place, |button| button.opacity(ui::kit::tokens::DISABLED_OPACITY)).on_click(cx.listener(move |this, _, _, cx| this.move_draft_column(place, false, cx))))
    }

    fn render_remember_row(&self, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        let table = self.active_table_name()?;
        let remember = self.mysql.page.columns_draft.remember;
        let tick = Checkbox::new("db-columns-remember").checked(remember).on_click(cx.listener(|this, _, _, cx| this.edit_columns_draft(|draft, _| draft.remember = !draft.remember, cx)));
        Some(h_flex().px_3().gap_2().items_center().child(tick).child(div().text_size(ui::kit::tokens::text_ui_sm(cx)).child(format!("Remember for {table}"))))
    }

    pub(crate) fn render_columns_drawer(&self, cx: &mut Context<Self>) -> AnyElement {
        let palette = ::theme::palette(cx);
        let Some(result) = self.mysql.grid.as_ref() else {
            return div().p_3().text_size(ui::kit::tokens::text_ui_sm(cx)).text_color(palette.text_muted).child("Run a query to choose its columns.").into_any_element();
        };
        let search = self.mysql.columns_search.read(cx).value().trim().to_lowercase();
        let draft = &self.mysql.page.columns_draft;
        let last_place = draft.order.len().saturating_sub(1);
        let rows: Vec<AnyElement> = draft
            .order
            .iter()
            .enumerate()
            .filter_map(|(place, position)| Some((place, *position, result.grid.columns.get(*position)?)))
            .filter(|(_, _, name)| name.to_lowercase().contains(&search))
            .map(|(place, position, name)| self.render_column_row(place, position, name, last_place, cx).into_any_element())
            .collect();
        let summary = format!("{} of {} columns ticked", draft.checked.len(), result.grid.columns.len());
        v_flex()
            .size_full()
            .gap_2()
            .py_2()
            .child(div().px_3().child(Input::new(&self.mysql.columns_search).cleanable(true)))
            .child(self.render_columns_actions(cx))
            .child(div().px_3().text_size(ui::kit::tokens::text_ui_sm(cx)).text_color(palette.text_muted).child(summary))
            .child(div().id("db-columns-list").flex_1().min_h_0().overflow_y_scrollbar().child(v_flex().children(rows)))
            .children(self.render_remember_row(cx))
            .child(div().px_3().child(Button::new("db-columns-apply").primary().label("Apply").on_click(cx.listener(|this, _, _, cx| this.apply_columns(cx)))))
            .into_any_element()
    }
}
