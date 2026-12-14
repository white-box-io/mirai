//! The Todo page's issue views: the grouped list (dense rows, folding groups, quick add).

use gpui_kit::component::scroll::ScrollableElement as _;
use agent::todos::{Priority, Status, now_seconds};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::Input;
use gpui_kit::component::menu::DropdownMenu as _;
use gpui_kit::component::{ActiveTheme as _, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use ui::kit::settings::settings_empty_state;
use ui::kit::tokens;

use crate::sidebar::relative_time;
use crate::todo_view::{TodoView, due_color, due_label, label_chip, priority_glyph, priority_items, status_glyph, status_items};

const ROW_HEIGHT: Pixels = px(36.);
const ID_WIDTH: Pixels = px(64.);

struct RowData {
    id: u64,
    display_id: String,
    title: String,
    status: Status,
    priority: Priority,
    labels: Vec<String>,
    due: Option<String>,
    updated: u64,
}

impl TodoView {
    fn row_groups(&self) -> Vec<(Status, Vec<RowData>)> {
        self.store
            .grouped(&self.filter)
            .into_iter()
            .map(|(status, todos)| {
                let rows = todos
                    .into_iter()
                    .map(|todo| RowData {
                        id: todo.id,
                        display_id: self.store.display_id(todo),
                        title: todo.title.clone(),
                        status: todo.status,
                        priority: todo.priority,
                        labels: todo.labels.clone(),
                        due: todo.due.clone(),
                        updated: todo.updated,
                    })
                    .collect();
                (status, rows)
            })
            .collect()
    }

    fn render_quick_add(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        h_flex()
            .flex_none()
            .h(px(40.))
            .px_3()
            .gap_2()
            .items_center()
            .border_b_1()
            .border_color(ui::synara::inset_border(cx))
            .child(ui::mirai_icon("plus").size(tokens::ICON_16).text_color(cx.theme().muted_foreground))
            .child(div().flex_1().min_w_0().child(Input::new(&self.quick_add).appearance(false)))
    }

    fn render_empty(&self, cx: &mut Context<Self>) -> AnyElement {
        if self.store.todos.is_empty() {
            return div().py_10().child(settings_empty_state("No issues yet", "Type a title above and press Enter, or press C. Agents can add issues too.", cx)).into_any_element();
        }
        let clear = Button::new("todo-clear-filters").outline().label("Clear filters").on_click(cx.listener(|this, _, window, cx| this.clear_filters(window, cx)));
        v_flex().py_10().gap_3().items_center().child(settings_empty_state("No matching issues", "Nothing fits the filter or search.", cx)).child(clear).into_any_element()
    }

    pub(crate) fn render_list(&mut self, compact: bool, cx: &mut Context<Self>) -> AnyElement {
        let groups = self.row_groups();
        let shown: usize = groups.iter().map(|(_, rows)| rows.len()).sum();
        let mut list = v_flex().w_full();
        if shown == 0 {
            list = list.child(self.render_empty(cx));
        }
        for (index, (status, rows)) in groups.into_iter().enumerate() {
            if rows.is_empty() {
                continue;
            }
            let folded = self.collapsed.contains(&status);
            list = list.child(self.render_group_header(index, status, rows.len(), folded, cx));
            if !folded {
                for row in &rows {
                    list = list.child(self.render_row(row, compact, cx));
                }
            }
        }
        v_flex()
            .size_full()
            .child(self.render_quick_add(cx))
            .child(div().id("todo-list").flex_1().min_h_0().overflow_y_scrollbar().child(list))
            .into_any_element()
    }

    fn render_group_header(&self, index: usize, status: Status, count: usize, folded: bool, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme().clone();
        h_flex()
            .id(("todo-group", index))
            .h(px(32.))
            .px_3()
            .gap_2()
            .items_center()
            .bg(tokens::muted_fill(cx))
            .cursor_pointer()
            .child(ui::mirai_icon(if folded { "chevron-right" } else { "chevron-down" }).size(tokens::ICON_14).text_color(theme.muted_foreground))
            .child(status_glyph(status, cx))
            .child(div().text_size(tokens::text_ui(cx)).font_weight(FontWeight::MEDIUM).child(status.label()))
            .child(div().text_size(tokens::text_ui_sm(cx)).text_color(theme.muted_foreground).child(count.to_string()))
            .on_click(cx.listener(move |this, _, _, cx| this.toggle_group(status, cx)))
    }

    fn render_row(&self, row: &RowData, compact: bool, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let id = row.id;
        let view = cx.entity();
        let group = SharedString::from(format!("todo-row-{id}"));
        let (is_cursor, is_open, is_selected) = (self.cursor == Some(id), self.detail.as_ref().is_some_and(|detail| detail.id == id), self.selected.contains(&id));
        let status_picker = {
            let view = view.clone();
            let current = row.status;
            Button::new(("todo-row-status", id as usize)).ghost().with_size(px(24.)).icon(status_glyph(row.status, cx)).tooltip("Status").dropdown_menu(move |menu, _, _| status_items(menu, &view, id, current))
        };
        let priority_picker = {
            let view = view.clone();
            let current = row.priority;
            Button::new(("todo-row-priority", id as usize)).ghost().with_size(px(24.)).icon(priority_glyph(row.priority, cx)).tooltip("Priority").dropdown_menu(move |menu, _, _| priority_items(menu, &view, id, current))
        };
        let mut content = h_flex()
            .id(("todo-row-open", id as usize))
            .flex_1()
            .min_w_0()
            .h_full()
            .gap_2()
            .items_center()
            .cursor_pointer()
            .child(div().flex_none().w(ID_WIDTH).text_size(tokens::text_ui_sm(cx)).text_color(theme.muted_foreground).child(row.display_id.clone()))
            .child(div().flex_1().min_w_0().truncate().text_size(tokens::text_ui(cx)).when(matches!(row.status, Status::Done | Status::Cancelled), |title| title.text_color(theme.muted_foreground)).child(row.title.clone()))
            .on_click(cx.listener(move |this, _, window, cx| this.open_detail(id, window, cx)));
        if !compact {
            content = content.children(row.labels.iter().take(3).map(|label| label_chip(label, cx)));
        }
        if let Some(due) = row.due.as_ref() {
            content = content.child(div().flex_none().text_size(tokens::text_ui_sm(cx)).text_color(due_color(due, cx)).child(due_label(due)));
        }
        if !compact {
            content = content.child(div().flex_none().w(px(34.)).text_right().text_size(tokens::text_ui_sm(cx)).text_color(theme.muted_foreground.opacity(0.8)).child(relative_time(now_seconds().saturating_sub(row.updated))));
        }
        let actions = h_flex()
            .flex_none()
            .invisible()
            .group_hover(group.clone(), |style| style.visible())
            .child(Button::new(("todo-row-done", id as usize)).ghost().with_size(px(24.)).icon(ui::mirai_icon("check").size(tokens::ICON_14)).tooltip("Mark done").on_click(cx.listener(move |this, _, _, cx| this.toggle_done(id, cx))))
            .child(Button::new(("todo-row-delete", id as usize)).ghost().with_size(px(24.)).icon(ui::mirai_icon("trash").size(tokens::ICON_14)).tooltip("Delete").on_click(cx.listener(move |this, _, _, cx| this.delete_todo(id, cx))));
        let hover_fill = tokens::row_hover(cx);
        h_flex()
            .group(group)
            .h(ROW_HEIGHT)
            .w_full()
            .px_3()
            .gap_1()
            .items_center()
            .border_b_1()
            .border_color(ui::synara::inset_border(cx).opacity(0.5))
            .when(is_open, |row| row.bg(tokens::sidebar_selected(cx)))
            .when(is_selected && !is_open, |row| row.bg(theme.primary.opacity(0.1)))
            .when(is_cursor, |row| row.border_l_2().border_color(theme.primary))
            .hover(move |style| style.bg(hover_fill))
            .child(status_picker)
            .child(priority_picker)
            .child(content)
            .child(actions)
            .into_any_element()
    }
}
