//! Review: "N files +a −d" and the branch, the changed files, the picked file's diff with line numbers,
//! a note for the worker, and Approve / Send back of equal width.

use agent::changes::{DiffLineKind, FileChange};
use gpui_kit::component::input::Input;
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use hub::HubCall;

use super::diff_lines::numbered;
use crate::MmwmWindow;
use crate::data::details::{file_name, read_branch};
use crate::look;

/// Said to the worker when you send work back without a note.
const DEFAULT_FIX_NOTE: &str = "Please check your changes again and fix what is wrong before I approve them.";

fn line_fill(kind: DiffLineKind, cx: &App) -> Option<Hsla> {
    match kind {
        DiffLineKind::Added => Some(look::green(cx).opacity(0.09)),
        DiffLineKind::Removed => Some(look::red(cx).opacity(0.08)),
        _ => None,
    }
}

fn diff_view(change: &FileChange, file_text: Option<&str>, cx: &App) -> Div {
    let rows = numbered(&change.lines, file_text).into_iter().map(|line| {
        let sign = match line.kind {
            DiffLineKind::Added => "+",
            DiffLineKind::Removed => "-",
            _ => " ",
        };
        let number = line.number.map(|number| number.to_string()).unwrap_or_default();
        h_flex()
            .px(px(6.))
            .gap(px(6.))
            .when_some(line_fill(line.kind, cx), |row, fill| row.bg(fill))
            .child(div().w(px(26.)).flex_none().text_color(look::faint(cx)).child(number))
            .child(div().w(px(8.)).flex_none().text_color(look::muted(cx)).child(sign))
            .child(div().flex_1().min_w_0().truncate().text_color(if line.kind == DiffLineKind::Hunk { look::faint(cx) } else { look::ink(cx) }).child(line.text))
    });
    v_flex().border_1().border_color(look::box_edge(cx)).py(px(2.)).font_family(look::mono(cx)).text_size(px(11.)).children(rows)
}

impl MmwmWindow {
    pub(super) fn render_review_tab(&mut self, thread_id: &str, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let (changes, folder) = {
            let hub = self.hub.read();
            match hub.thread(thread_id) {
                Some(thread) => (thread.changes.clone(), thread.cwd.clone()),
                None => (Vec::new(), String::new()),
            }
        };
        if changes.is_empty() {
            return div().p(px(14.)).text_size(px(12.5)).text_color(look::muted(cx)).child("No changes to review yet.").into_any_element();
        }
        let picked = self.review_file.clone().filter(|path| changes.iter().any(|change| change.path == *path)).unwrap_or_else(|| changes[0].path.clone());
        let (added, removed) = (changes.iter().map(|change| change.added).sum::<usize>(), changes.iter().map(|change| change.removed).sum::<usize>());
        let header = h_flex()
            .gap(px(8.))
            .items_center()
            .text_size(px(12.5))
            .child(div().font_weight(FontWeight::MEDIUM).child(format!("{} files", changes.len())))
            .child(look::mono_text(format!("+{added}"), 11.5, look::green(cx), cx))
            .child(look::mono_text(format!("−{removed}"), 11.5, look::red(cx), cx))
            .child(div().flex_1())
            .children(read_branch(&folder).map(|branch| look::mono_text(branch, 11., look::muted(cx), cx).max_w(px(110.)).truncate()));
        let files: Vec<AnyElement> = changes.iter().map(|change| self.review_file_row(change, change.path == picked, cx).into_any_element()).collect();
        let shown = changes.iter().find(|change| change.path == picked);
        let file_text = shown.and_then(|change| std::fs::read_to_string(std::path::Path::new(&folder).join(&change.path)).ok());
        let diff = shown.map(|change| diff_view(change, file_text.as_deref(), cx));
        let scroll = v_flex().id("mmwm-review").flex_1().min_h_0().overflow_y_scroll().gap(px(10.)).child(header).child(v_flex().children(files)).children(diff);
        v_flex().size_full().p(px(12.)).gap(px(10.)).child(scroll).child(self.review_actions(thread_id, cx)).into_any_element()
    }

    fn review_file_row(&self, change: &FileChange, selected: bool, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let hover = look::hover_fill(cx);
        let path = change.path.clone();
        h_flex()
            .id(SharedString::from(format!("mmwm-review-file-{}", change.path)))
            .h(px(28.))
            .px(px(8.))
            .gap(px(8.))
            .items_center()
            .cursor_pointer()
            .when(selected, |row| row.bg(look::selected_fill(cx)))
            .when(!selected, move |row| row.hover(move |style| style.bg(hover)))
            .child(ui::mirai_icon("file").size(px(13.)).text_color(look::muted(cx)))
            .child(div().flex_1().min_w_0().truncate().font_family(look::mono(cx)).text_size(px(12.)).child(file_name(&change.path)))
            .when(change.added > 0, |row| row.child(look::mono_text(format!("+{}", change.added), 11., look::green(cx), cx)))
            .when(change.removed > 0, |row| row.child(look::mono_text(format!("−{}", change.removed), 11., look::red(cx), cx)))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.review_file = Some(path.clone());
                cx.notify();
            }))
    }

    fn review_actions(&self, thread_id: &str, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let (approve_id, send_back_id) = (thread_id.to_string(), thread_id.to_string());
        let approve = look::ink_button("mmwm-review-approve", "Approve", cx).flex_1().on_click(cx.listener(move |this, _, _, _| {
            this.hub.send(HubCall::ReviewSeen { thread_id: approve_id.clone(), reader_thread: None });
        }));
        let send_back = look::outline_button("mmwm-review-send-back", "Send back", cx).flex_1().on_click(cx.listener(move |this, _, window, cx| this.send_back(send_back_id.clone(), window, cx)));
        v_flex().gap(px(8.)).child(Input::new(&self.review_note)).child(h_flex().gap(px(8.)).child(approve).child(send_back))
    }

    /// The note (or a plain default) goes back to the worker, which works on it again.
    pub(crate) fn send_back(&mut self, thread_id: String, window: &mut Window, cx: &mut Context<Self>) {
        let typed = self.review_note.read(cx).value().trim().to_string();
        let note = if typed.is_empty() { DEFAULT_FIX_NOTE.to_string() } else { typed };
        self.hub.send(HubCall::ReviewFix { thread_id, note, caller_thread: None });
        self.review_note.update(cx, |input, cx| input.set_value("", window, cx));
        cx.notify();
    }
}
