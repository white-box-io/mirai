//! Review's left side: the changed files (a full ring once you have opened one), their notes, and the checks.

use agent::thread::ChatItem;
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::{ReviewData, same_file};
use crate::MmwmWindow;
use crate::data::shown::ChangeRow;
use crate::kit::{Sound, play};
use crate::look;
use crate::window::regions::Region;

const LIST_WIDTH: Pixels = px(304.);

fn section_head(title: &'static str, right: String, cx: &App) -> Div {
    h_flex().h(px(40.)).px(px(20.)).items_center().justify_between().child(look::small(title, cx)).child(look::number(right, look::muted(cx), cx))
}

impl MmwmWindow {
    fn is_read(&self, file: &ChangeRow) -> bool {
        self.review.read.contains(&(file.path.clone(), file.added, file.removed))
    }

    /// "This thread | Whole branch", shown when the thread's folder is a git repo.
    fn scope_switch(&self, data: &ReviewData, cx: &mut Context<Self>) -> Option<Div> {
        if !self.review.facts(&data.folder).is_some_and(|facts| facts.is_repo) {
            return None;
        }
        let tab = |id: &'static str, label: &'static str, whole_branch: bool, cx: &mut Context<Self>| {
            let active = self.review.whole_branch == whole_branch;
            div()
                .id(id)
                .h_full()
                .px(px(8.))
                .flex()
                .items_center()
                .cursor_pointer()
                .text_size(look::TEXT_SMALL)
                .text_color(if active { look::ink(cx) } else { look::muted(cx) })
                .border_b_2()
                .border_color(if active { look::ink(cx) } else { transparent_black() })
                .child(label)
                .on_click(cx.listener(move |this, _, _, cx| {
                    if this.review.whole_branch == whole_branch {
                        return;
                    }
                    play(Sound::TabSwitch);
                    this.review.whole_branch = whole_branch;
                    this.review.picked = None;
                    this.review.noting = None;
                    this.redraw(Region::Page, cx);
                }))
        };
        Some(
            h_flex()
                .h(px(40.))
                .flex_none()
                .px(px(12.))
                .gap(px(4.))
                .items_center()
                .border_b_1()
                .border_color(look::hairline(cx))
                .child(tab("mmwm-review-scope-thread", "This thread", false, cx))
                .child(tab("mmwm-review-scope-branch", "Whole branch", true, cx)),
        )
    }

    /// The list's frame with only the scope switch, for when the chosen scope has no files.
    pub(super) fn render_file_list_empty(&self, data: &ReviewData, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        v_flex().w(LIST_WIDTH).h_full().flex_none().border_r_1().border_color(look::hairline(cx)).children(self.scope_switch(data, cx))
    }

    pub(super) fn render_file_list(&self, data: &ReviewData, shown: &ChangeRow, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let read = data.shown.iter().filter(|file| self.is_read(file)).count();
        let rows: Vec<AnyElement> = data
            .shown
            .iter()
            .enumerate()
            .map(|(index, file)| {
                let notes = data.notes.iter().filter(|note| same_file(&note.path, &file.path)).count();
                self.review_file_row(index, file, file.path == shown.path, notes, cx)
            })
            .collect();
        let checks = match &data.checks {
            Some(ChatItem::Checks { results, skipped }) if data.base.is_none() => Some(v_flex().mt(px(12.)).child(section_head("Checks", String::new(), cx)).child(div().px(px(20.)).child(ui::checks_line(results, skipped, cx)))),
            _ => None,
        };
        v_flex()
            .id("mmwm-review-files")
            .w(LIST_WIDTH)
            .h_full()
            .flex_none()
            .overflow_y_scroll()
            .border_r_1()
            .border_color(look::hairline(cx))
            .children(self.scope_switch(data, cx))
            .child(section_head("Files", format!("{read} of {} read", data.shown.len()), cx))
            .children(rows)
            .children(checks)
    }

    fn review_file_row(&self, index: usize, file: &ChangeRow, selected: bool, notes: usize, cx: &mut Context<Self>) -> AnyElement {
        let hover = look::hover_fill(cx);
        let path = file.path.clone();
        let read = self.is_read(file);
        let ring = if read { "check-circle" } else { "circle" };
        let noted = (notes > 0).then(|| {
            h_flex().flex_none().gap(px(3.)).items_center().child(ui::mirai_icon("message").size(px(11.)).text_color(look::amber(cx))).child(look::number(notes.to_string(), look::amber(cx), cx))
        });
        h_flex()
            .id(("mmwm-review-file", index))
            .h(px(36.))
            .flex_none()
            .px(px(20.))
            .gap(px(10.))
            .items_center()
            .cursor_pointer()
            .when(selected, |row| row.bg(look::selected_fill(cx)))
            .when(!selected, move |row| row.hover(move |style| style.bg(hover)))
            .child(ui::mirai_icon(ring).size(px(13.)).text_color(if read { look::muted(cx) } else { look::ink(cx) }))
            .child(look::code(file.file_name.clone(), look::ink(cx), cx).flex_1().min_w_0().truncate())
            .children(noted)
            .child(look::plus_minus(file.added, file.removed, cx))
            .on_click(cx.listener(move |this, _, _, cx| {
                play(Sound::Select);
                this.review.picked = Some(path.clone());
                this.review.noting = None;
                this.redraw(Region::Page, cx);
            }))
            .into_any_element()
    }
}
