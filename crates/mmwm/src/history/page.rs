//! How History looks: the search field, the filter tabs with the projects menu, and rows drawn only where seen.

use std::ops::Range;
use std::rc::Rc;

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::Input;
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenuItem};
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::rows::{HistoryFilter, HistoryRow};
use crate::MmwmWindow;
use crate::data::projects::ThreadRowData;
use crate::kit::{Sound, icon_button, play, provider_logo, status_ring};
use crate::look;

const ROW_HEIGHT: Pixels = px(44.);

impl MmwmWindow {
    pub(crate) fn render_history(&mut self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let rows = self.history.rows.clone();
        let threads = rows.iter().filter(|row| matches!(row, HistoryRow::Thread { .. })).count();
        let search = h_flex()
            .h(look::PAGE_HEADER_HEIGHT)
            .flex_none()
            .px(px(20.))
            .gap(px(8.))
            .items_center()
            .border_b_1()
            .border_color(look::hairline(cx))
            .child(ui::mirai_icon("search").size(px(15.)).text_color(look::muted(cx)))
            .child(div().flex_1().child(Input::new(&self.history.search).appearance(false)))
            .child(look::number(crate::kit::plural(threads, "thread"), look::muted(cx), cx));
        let page = v_flex().size_full().child(search).child(self.render_history_filters(cx));
        if rows.is_empty() {
            return page.child(v_flex().flex_1().items_center().justify_center().child(look::small("No threads here.", cx)));
        }
        let list = uniform_list("mmwm-history", rows.len(), cx.processor(move |this, range: Range<usize>, _, cx| this.history_range(&rows, range, cx)));
        page.child(list.flex_1().min_h_0().w_full())
    }

    fn history_range(&self, rows: &Rc<Vec<HistoryRow>>, range: Range<usize>, cx: &mut Context<Self>) -> Vec<AnyElement> {
        range
            .filter_map(|index| rows.get(index))
            .map(|row| match row {
                HistoryRow::Day(day) => h_flex().h(ROW_HEIGHT).px(px(20.)).pb(px(6.)).items_end().child(look::small(day.clone(), cx)).into_any_element(),
                HistoryRow::Thread { row, archived, found } => self.history_row(row, *archived, found.clone(), cx),
            })
            .collect()
    }

    fn render_history_filters(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let ink = look::ink(cx);
        let tabs: Vec<AnyElement> = HistoryFilter::EACH
            .iter()
            .map(|&(filter, label)| {
                let active = self.history.filter == filter;
                h_flex()
                    .id(label)
                    .relative()
                    .h_full()
                    .items_center()
                    .cursor_pointer()
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(if active { ink } else { look::muted(cx) })
                    .when(!active, move |tab| tab.hover(move |style| style.text_color(ink)))
                    .child(label)
                    .children(active.then(|| div().absolute().left_0().right_0().bottom(px(-1.)).h(px(2.)).bg(ink)))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        play(Sound::TabSwitch);
                        this.history.filter = filter;
                        this.refresh_history(cx);
                    }))
                    .into_any_element()
            })
            .collect();
        h_flex()
            .h(px(40.))
            .flex_none()
            .px(px(20.))
            .gap(px(18.))
            .items_center()
            .border_b_1()
            .border_color(look::hairline(cx))
            .children(tabs)
            .child(div().flex_1())
            .child(self.render_history_projects(cx))
    }

    fn render_history_projects(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let view = cx.entity();
        let chosen = self.history.project.clone();
        let mut names: Vec<String> = self.snapshot.projects.iter().chain(&self.snapshot.archived).map(|project| project.name.clone()).collect();
        names.sort_by_key(|name| name.to_lowercase());
        names.dedup();
        let content = h_flex()
            .gap(px(6.))
            .items_center()
            .child(ui::mirai_icon("folder").size(px(13.)).text_color(look::muted(cx)))
            .child(chosen.clone().unwrap_or_else(|| "All projects".into()))
            .child(ui::mirai_icon("chevron-down").size(px(12.)).text_color(look::muted(cx)));
        Button::new("mmwm-history-project").ghost().h(look::ROW_HEIGHT).px(px(8.)).child(content).dropdown_menu(move |mut menu, _, _| {
            let choices = std::iter::once(None).chain(names.iter().cloned().map(Some));
            for choice in choices {
                let view = view.clone();
                let label = choice.clone().unwrap_or_else(|| "All projects".into());
                menu = menu.item(PopupMenuItem::new(label).checked(choice == chosen).on_click(move |_, _, cx| {
                    view.update(cx, |this, cx| {
                        play(Sound::Select);
                        this.history.project = choice.clone();
                        this.refresh_history(cx);
                    })
                }));
            }
            ui::picker_menu(menu)
        })
    }

    fn history_row(&self, row: &ThreadRowData, archived: bool, found: Option<String>, cx: &mut Context<Self>) -> AnyElement {
        let open_id = row.id.clone();
        let hover = look::hover_fill(cx);
        let title_color = if archived { look::muted(cx) } else { look::ink(cx) };
        let title = div().min_w_0().truncate().text_color(title_color).child(row.title.clone());
        let word = (!archived && row.phase.needs_a_word()).then(|| div().flex_none().text_size(look::TEXT_SMALL).text_color(look::phase_color(row.phase, cx)).child(row.phase.label()));
        let found = found.map(|line| look::small(line, cx).flex_1().min_w_0().truncate());
        h_flex()
            .id(SharedString::from(format!("mmwm-history-{}", row.id)))
            .group("mmwm-history-row")
            .h(ROW_HEIGHT)
            .w_full()
            .px(px(20.))
            .gap(px(12.))
            .items_center()
            .cursor_pointer()
            .hover(move |style| style.bg(hover))
            .child(status_ring(row.phase, 0, cx))
            .child(h_flex().flex_1().min_w_0().gap(px(10.)).items_center().child(title).children(word).children(found))
            .child(h_flex().flex_none().invisible().group_hover("mmwm-history-row", |style| style.visible()).children(self.history_actions(row, archived, cx)))
            .child(look::small(row.project_name.clone(), cx).w(px(120.)).flex_none().truncate())
            .child(provider_logo(&row.provider, px(14.), cx))
            .child(look::number(row.age.clone(), look::muted(cx), cx).w(px(32.)).text_right())
            .on_click(cx.listener(move |this, _, window, cx| {
                play(Sound::ThreadSelect);
                this.open_thread(open_id.clone(), window, cx);
            }))
            .into_any_element()
    }

    fn history_actions(&self, row: &ThreadRowData, archived: bool, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let (pin_id, archive_id, pinned) = (row.id.clone(), row.id.clone(), row.pinned);
        let (icon, tip) = if archived { ("undo", "Bring back") } else { ("archive", "Archive") };
        let archive = icon_button(SharedString::from(format!("mmwm-history-archive-{}", row.id)), icon, tip, 24., cx).on_click(cx.listener(move |this, _, _, cx| {
            cx.stop_propagation();
            this.archive_thread(archive_id.clone(), !archived, cx);
        }));
        let pin = (!archived).then(|| {
            icon_button(SharedString::from(format!("mmwm-history-pin-{}", row.id)), "pin", if pinned { "Unpin" } else { "Pin" }, 24., cx)
                .on_click(cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    this.pin_thread(pin_id.clone(), !pinned);
                }))
                .into_any_element()
        });
        pin.into_iter().chain([archive.into_any_element()]).collect()
    }
}
