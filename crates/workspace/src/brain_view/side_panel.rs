//! The Brain tab's side panel: the picked file's card or the busiest files, then the short live list.

use gpui_kit::component::button::Button;
use gpui_kit::component::{Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use project_brain::map::MapFile;
use ui::kit::shell::icon_button::small_icon_button;

use super::{BrainView, RIGHT_WIDTH, SIDE_LIVE_ROWS, age, clock, kind_label, layout, now_millis, palette, thousands};
use crate::drawer::{group_label, list_row, meta_text};

impl BrainView {
    pub(super) fn render_side(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let colors = ::theme::palette(cx);
        let now = now_millis();
        let mut side = v_flex().id("brain-side").flex_1().min_h_0().overflow_y_scroll().pb_3();
        side = match self.selected.as_ref().and_then(|path| self.files.iter().find(|file| &file.path == path)) {
            Some(file) => side.child(self.render_selected(file, now, cx)),
            None => side.child(self.render_busiest(now, cx)),
        };
        side = side.child(section_title("Live", self.live.len().min(SIDE_LIVE_ROWS), cx));
        if self.live.is_empty() {
            side = side.child(div().px_3().py_1().text_size(ui::kit::tokens::text_ui_sm(cx)).text_color(colors.text_muted).child("Agents' reads and edits show here as they happen."));
        }
        for (index, event) in self.live.iter().take(SIDE_LIVE_ROWS).enumerate() {
            let path = event.path.clone();
            let name = path.rsplit('/').next().unwrap_or(&path).to_string();
            let kind = kind_label(&event.kind);
            let kind_color = match event.kind.as_str() {
                "edit" => colors.accent,
                "reread" => colors.amber,
                _ => colors.text_muted,
            };
            side = side.child(
                list_row(("brain-live", index), false, cx)
                    .h(px(24.))
                    .px_3()
                    .text_size(ui::kit::tokens::text_ui_sm(cx))
                    .child(div().flex_none().w(px(36.)).font_family(::theme::CODE_FONT).text_color(colors.text_muted).child(clock(event.time)))
                    .child(div().flex_none().w(px(52.)).text_color(kind_color).child(kind))
                    .child(div().flex_1().min_w_0().truncate().text_color(colors.text).child(name))
                    .child(div().flex_none().max_w(px(90.)).truncate().text_color(colors.text_muted).child(event.agent.clone()))
                    .on_click(cx.listener(move |this, _, _, cx| this.reveal(path.clone(), cx))),
            );
        }
        v_flex().flex_none().w(RIGHT_WIDTH).h_full().border_l_1().border_color(colors.line).bg(colors.panel).child(side)
    }

    fn render_selected(&self, file: &MapFile, now: i64, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let colors = ::theme::palette(cx);
        let name = file.path.rsplit('/').next().unwrap_or(&file.path).to_string();
        let folder = layout::folder_of(&file.path);
        let meta = |label: &'static str, value: String| {
            h_flex().gap_2().text_size(ui::kit::tokens::text_ui_sm(cx)).child(div().flex_none().w(px(70.)).text_color(colors.text_muted).child(label)).child(div().flex_1().min_w_0().truncate().text_color(colors.text).child(value))
        };
        let today = if file.reads + file.rereads + file.edits == 0 {
            "No agent actions".to_string()
        } else {
            format!("{} reads, {} re-reads, {} edits", file.reads, file.rereads, file.edits)
        };
        let last = if file.last_time > 0 { format!("{} by {}", age(now - file.last_time), if file.last_agent.is_empty() { "an agent" } else { &file.last_agent }) } else { "Not today".to_string() };
        let card = self.card.clone();
        v_flex()
            .p_3()
            .gap_2()
            .border_b_1()
            .border_color(colors.line)
            .child(
                h_flex()
                    .gap_2()
                    .items_center()
                    .child(div().flex_none().size(px(9.)).rounded(ui::kit::tokens::radius_xs()).bg(palette::kind_color(&file.lang)))
                    .child(div().flex_1().min_w_0().truncate().text_size(ui::kit::tokens::text_ui(cx)).font_weight(FontWeight::MEDIUM).text_color(colors.text).child(name))
                    .child(small_icon_button("brain-clear", "close", cx).tooltip("Back to the busiest files").on_click(cx.listener(|this, _, _, cx| this.clear_selection(cx)))),
            )
            .when(!folder.is_empty(), |card| card.child(div().text_size(ui::kit::tokens::text_ui_sm(cx)).truncate().text_color(colors.text_muted).child(folder)))
            .when(!file.purpose.is_empty(), |card| card.child(div().text_size(ui::kit::tokens::text_ui_sm(cx)).text_color(colors.text).child(file.purpose.clone())))
            .child(meta("Size", format!("{} lines \u{b7} {}", thousands(file.lines as u64), palette::kind_label(&file.lang))))
            .child(meta("Today", today))
            .child(meta("Last", last))
            .child(h_flex().gap_2().child(Button::new("brain-open-file").outline().small().icon(ui::mirai_icon("file")).label("Open file").on_click(cx.listener(|this, _, _, cx| this.open_selected(cx)))))
            .child(match card {
                Some(text) => v_flex()
                    .mt_1()
                    .p_2()
                    .rounded(ui::kit::tokens::radius_md())
                    .bg(colors.recess)
                    .border_1()
                    .border_color(colors.line)
                    .text_size(ui::kit::tokens::text_ui_sm(cx))
                    .font_family(::theme::CODE_FONT)
                    .text_color(colors.text)
                    .children(text.lines().map(|line| div().min_h(px(14.)).child(line.to_string())))
                    .into_any_element(),
                None => div().text_size(ui::kit::tokens::text_ui_sm(cx)).text_color(colors.text_muted).child("Reading its card\u{2026}").into_any_element(),
            })
    }

    fn render_busiest(&self, now: i64, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let colors = ::theme::palette(cx);
        let mut busy: Vec<&MapFile> = self.files.iter().filter(|file| file.path.starts_with(&self.folder) && file.reads + file.rereads + file.edits > 0).collect();
        busy.sort_by(|a, b| (b.reads + b.rereads + b.edits * 2).cmp(&(a.reads + a.rereads + a.edits * 2)).then(b.last_time.cmp(&a.last_time)));
        busy.truncate(12);
        let mut list = v_flex().pb_2().border_b_1().border_color(colors.line).child(section_title("Busiest today", busy.len(), cx));
        if busy.is_empty() {
            list = list.child(div().px_3().py_1().text_size(ui::kit::tokens::text_ui_sm(cx)).text_color(colors.text_muted).child("No agent has touched files here today. Pick a box to see what the brain knows about it."));
        }
        for (index, file) in busy.into_iter().enumerate() {
            let path = file.path.clone();
            let name = path.rsplit('/').next().unwrap_or(&path).to_string();
            let counts = format!("{} reads{} \u{b7} {} edits", file.reads + file.rereads, if file.rereads > 0 { format!(" ({} again)", file.rereads) } else { String::new() }, file.edits);
            list = list.child(
                list_row(("brain-busy", index), false, cx)
                    .h(px(26.))
                    .px_3()
                    .text_size(ui::kit::tokens::text_ui_sm(cx))
                    .child(div().flex_none().size(px(7.)).rounded(ui::kit::tokens::radius_xs()).bg(palette::kind_color(&file.lang)))
                    .child(div().flex_1().min_w_0().truncate().text_color(colors.text).child(name))
                    .child(div().flex_none().text_color(colors.text_muted).child(counts))
                    .child(div().flex_none().w(px(52.)).text_right().text_color(colors.text_muted).child(if file.last_time > 0 { age(now - file.last_time) } else { String::new() }))
                    .on_click(cx.listener(move |this, _, _, cx| this.reveal(path.clone(), cx))),
            );
        }
        list
    }
}

fn section_title(title: &'static str, count: usize, cx: &App) -> Div {
    group_label(title, cx).mt_1().px_3().child(meta_text(count.to_string(), cx))
}
