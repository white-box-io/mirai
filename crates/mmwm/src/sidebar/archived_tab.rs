//! Archived: old threads by project, three each until you ask for all. Hover a row to bring it back or delete it.

use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::*;

use super::{row_shape, toggle};
use crate::MmwmWindow;
use crate::data::projects::{ProjectData, ThreadRowData};
use crate::kit::{Sound, icon_button, play};
use crate::look;

const ROWS_SHOWN: usize = 3;

impl MmwmWindow {
    pub(super) fn render_archived_tab(&mut self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let projects = self.snapshot.archived.clone();
        let nothing = projects.is_empty().then(|| div().px(px(8.)).py(px(6.)).child(look::small("Threads you archive show here.", cx)));
        let groups: Vec<AnyElement> = projects.iter().map(|project| self.render_archived_project(project, cx)).collect();
        v_flex().w_full().gap(px(8.)).children(nothing).children(groups)
    }

    fn render_archived_project(&self, project: &ProjectData, cx: &mut Context<Self>) -> AnyElement {
        let show_all = self.sidebar.all_archived.contains(&project.name);
        let count = project.threads.len();
        let shown = if show_all { count } else { ROWS_SHOWN.min(count) };
        let heading = h_flex()
            .h(look::ROW_HEIGHT)
            .px(px(8.))
            .items_center()
            .text_size(look::TEXT_SMALL)
            .font_weight(FontWeight::MEDIUM)
            .text_color(look::muted(cx))
            .child(div().flex_1().min_w_0().truncate().child(project.name.clone()))
            .child(look::number(count.to_string(), look::muted(cx), cx));
        let rows: Vec<AnyElement> = project.threads.iter().take(shown).map(|row| self.render_archived_thread(row, cx)).collect();
        let name = project.name.clone();
        let more = (count > ROWS_SHOWN).then(|| {
            row_shape(SharedString::from(format!("mmwm-archived-all-{}", project.name)), Some(look::ROW_HEIGHT), false, cx)
                .text_size(look::TEXT_SMALL)
                .text_color(look::muted(cx))
                .child(if show_all { "Show fewer".to_string() } else { format!("Show all {count}") })
                .on_click(cx.listener(move |this, _, _, cx| {
                    play(Sound::Toggle);
                    toggle(&mut this.sidebar.all_archived, &name);
                    cx.notify();
                }))
        });
        v_flex().w_full().gap(px(2.)).child(heading).children(rows).children(more).into_any_element()
    }

    fn render_archived_thread(&self, row: &ThreadRowData, cx: &mut Context<Self>) -> AnyElement {
        let selected = self.page().thread_id() == Some(row.id.as_str());
        let (open_id, restore_id, delete_id) = (row.id.clone(), row.id.clone(), row.id.clone());
        let restore = icon_button(SharedString::from(format!("mmwm-restore-{}", row.id)), "undo", "Bring back", 20., cx).on_click(cx.listener(move |this, _, _, cx| {
            cx.stop_propagation();
            this.archive_thread(restore_id.clone(), false, cx);
        }));
        let delete = icon_button(SharedString::from(format!("mmwm-delete-{}", row.id)), "trash", "Delete", 20., cx).on_click(cx.listener(move |this, _, window, cx| {
            cx.stop_propagation();
            this.delete_thread(delete_id.clone(), window, cx);
        }));
        let on_hover = h_flex().flex_none().invisible().group_hover("mmwm-archived", |style| style.visible()).child(restore).child(delete);
        row_shape(SharedString::from(format!("mmwm-archived-{}", row.id)), Some(look::NAV_ROW_HEIGHT), selected, cx)
            .group("mmwm-archived")
            .child(div().flex_1().min_w_0().truncate().text_color(look::muted(cx)).child(row.title.clone()))
            .child(on_hover)
            .child(look::number(row.age.clone(), look::muted(cx), cx))
            .on_click(cx.listener(move |this, _, window, cx| {
                play(Sound::ThreadSelect);
                this.open_thread(open_id.clone(), window, cx);
            }))
            .into_any_element()
    }
}
