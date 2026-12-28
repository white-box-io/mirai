use crate::database::prelude::*;
use ui::kit::shell::icon_button::small_icon_button;

/// Page positions to show: first, last, and the current page with its neighbours. `None` is a gap.
pub(crate) fn page_numbers(current: usize, last: usize) -> Vec<Option<usize>> {
    let mut wanted: Vec<usize> = [0, current.saturating_sub(1), current, current + 1, last].into_iter().filter(|page| *page <= last).collect();
    wanted.sort_unstable();
    wanted.dedup();
    let mut numbers = Vec::new();
    for page in wanted {
        let gap = numbers.last().is_some_and(|previous: &Option<usize>| previous.is_some_and(|previous| page > previous + 1));
        if gap {
            numbers.push(None);
        }
        numbers.push(Some(page));
    }
    numbers
}

fn page_size_menu(menu: PopupMenu, view: &Entity<MiraiWindow>) -> PopupMenu {
    PAGE_SIZES.iter().fold(menu, |menu, size| {
        let (view, size) = (view.clone(), *size);
        menu.item(PopupMenuItem::new(size.to_string()).on_click(move |_, _, cx| view.update(cx, |this, cx| this.set_page_size(size, cx))))
    })
}

fn export_menu(menu: PopupMenu, view: &Entity<MiraiWindow>) -> PopupMenu {
    [("Selected rows", ExportScope::Selected), ("This page", ExportScope::Page), ("All rows from server", ExportScope::AllRows)].into_iter().fold(menu, |menu, (label, scope)| {
        let view = view.clone();
        menu.item(PopupMenuItem::new(label).on_click(move |_, _, cx| view.update(cx, |this, cx| this.export_result(scope, cx))))
    })
}

impl MiraiWindow {
    fn db_page_button(&self, page: usize, current: usize, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        Button::new(("db-page", page)).ghost().h(px(26.)).label((page + 1).to_string()).selected(page == current).disabled(self.mysql.tool_busy).on_click(cx.listener(move |this, _, _, cx| this.load_page(page, cx)))
    }

    fn render_pager(&self, result: &QueryResult, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let palette = ::theme::palette(cx);
        let current = result.page;
        let busy = self.mysql.tool_busy;
        let last = result.total_pages().map(|pages| pages - 1);
        let has_next = last.map_or(result.grid.rows.len() >= result.page_size, |last| current < last);
        let numbers = match last {
            Some(last) => page_numbers(current, last),
            None => vec![Some(current)],
        };
        let mut pager = h_flex().gap_1().items_center();
        let no_previous = busy || current == 0;
        pager = pager.child(small_icon_button("db-page-prev", "chevron-left", cx).tooltip("Previous page").disabled(no_previous).when(no_previous, |button| button.opacity(ui::kit::tokens::DISABLED_OPACITY)).on_click(cx.listener(move |this, _, _, cx| this.load_page(current.saturating_sub(1), cx))));
        for number in numbers {
            pager = match number {
                Some(page) => pager.child(self.db_page_button(page, current, cx)),
                None => pager.child(div().px_1().text_color(palette.text_muted).child("…")),
            };
        }
        let no_next = busy || !has_next;
        pager.child(small_icon_button("db-page-next", "chevron-right", cx).tooltip("Next page").disabled(no_next).when(no_next, |button| button.opacity(ui::kit::tokens::DISABLED_OPACITY)).on_click(cx.listener(move |this, _, _, cx| this.load_page(current + 1, cx))))
    }

    fn render_selection_info(&self, result: &QueryResult, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let muted = ::theme::palette(cx).text_muted;
        let select_all_label = result.total.map(|total| format!("Select all {total}"));
        h_flex()
            .gap_2()
            .items_center()
            .text_size(ui::kit::tokens::text_ui_sm(cx))
            .child(div().text_color(muted).child(format!("{} selected", result.selected_count())))
            .children(select_all_label.map(|label| Button::new("db-select-all-total").ghost().label(label).disabled(result.all_selected).on_click(cx.listener(|this, _, _, cx| this.select_every_row(cx)))))
            .when(result.selected_count() > 0, |row| row.child(Button::new("db-clear-selection").ghost().label("Clear").on_click(cx.listener(|this, _, _, cx| this.clear_selected_rows(cx)))))
    }

    /// Footer: selection, pager, page size, copy and the export menu.
    pub(crate) fn render_result_footer(&self, result: &QueryResult, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let palette = ::theme::palette(cx);
        let view = cx.entity();
        let (size_view, export_view) = (view.clone(), view);
        h_flex()
            .w_full()
            .min_h(px(44.))
            .px_2()
            .gap_3()
            .flex_wrap()
            .items_center()
            .border_t_1()
            .border_color(palette.line)
            .child(self.render_selection_info(result, cx))
            .child(div().flex_1())
            .child(self.render_pager(result, cx))
            .child(div().flex_1())
            .child(Button::new("db-page-size").outline().h(px(28.)).label(format!("{} / page", result.page_size)).dropdown_caret(true).dropdown_menu(move |menu, _, _| page_size_menu(menu, &size_view)))
            .child(small_icon_button("db-copy-rows", "copy", cx).tooltip("Copy the ticked rows, or this page").on_click(cx.listener(|this, _, _, cx| this.copy_result(cx))))
            .child(Button::new("db-export").outline().h(px(28.)).icon(ui::mirai_icon("download")).label("Export xlsx").dropdown_caret(true).dropdown_menu(move |menu, _, _| export_menu(menu, &export_view)))
    }

    fn select_every_row(&mut self, cx: &mut Context<Self>) {
        if let Some(result) = self.mysql.grid.as_mut() {
            result.select_everything();
        }
        cx.notify();
    }

    fn clear_selected_rows(&mut self, cx: &mut Context<Self>) {
        if let Some(result) = self.mysql.grid.as_mut() {
            result.clear_selection();
        }
        cx.notify();
    }
}
