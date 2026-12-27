//! The edit card under a finished reply: changed files, a short diff, and Undo, Review, Keep.

use std::cell::RefCell;
use std::collections::HashMap;

use agent::changes::{DiffLineKind, FileChange};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{ActiveTheme as _, Sizable as _, h_flex, v_flex};
use gpui_kit::*;

use super::ThreadSnapshot;
use super::thread_changes::{diff_line, line_counts, revert_all_key};
use crate::MiraiWindow;

const FILES_SHOWN: usize = 4;
const PREVIEW_LINES: usize = 6;

/// Files, added and removed lines of a card; a later edit changes it, and the card opens again.
type CardSize = (usize, usize, usize);

thread_local! {
    /// Cards kept this session, by thread id.
    static KEPT: RefCell<HashMap<String, CardSize>> = RefCell::new(HashMap::new());
}

/// The first changed lines of a file, copied into the snapshot for the card.
pub(super) fn preview_lines(lines: &[(DiffLineKind, String)]) -> Vec<(DiffLineKind, String)> {
    lines
        .iter()
        .filter(|(kind, _)| matches!(kind, DiffLineKind::Added | DiffLineKind::Removed))
        .take(PREVIEW_LINES)
        .map(|(kind, text)| (kind.clone(), text.clone()))
        .collect()
}

fn card_size(changes: &[FileChange]) -> CardSize {
    (changes.len(), changes.iter().map(|change| change.added).sum(), changes.iter().map(|change| change.removed).sum())
}

impl MiraiWindow {
    pub(super) fn render_edit_card(&self, thread: &ThreadSnapshot, cx: &mut Context<Self>) -> AnyElement {
        let size = card_size(&thread.changes);
        if KEPT.with(|kept| kept.borrow().get(&thread.id) == Some(&size)) {
            return self.render_kept_card(size, cx).into_any_element();
        }
        let mut card = ui::chat_card(cx);
        for (index, change) in thread.changes.iter().take(FILES_SHOWN).enumerate() {
            card = card.child(self.render_card_file(index, change, thread, cx));
            if index == 0 && !change.lines.is_empty() {
                card = card.child(self.render_card_diff(change, cx));
            }
        }
        let hidden = thread.changes.len().saturating_sub(FILES_SHOWN);
        if hidden > 0 {
            let palette = ::theme::palette(cx);
            card = card.child(div().h(px(32.)).px(px(10.)).pt(px(6.)).border_t_1().border_color(palette.line).text_size(ui::synara::ui_sm_size(cx)).text_color(palette.text_muted).child(format!("{hidden} more files")));
        }
        card.child(self.render_card_foot(thread, size, cx)).into_any_element()
    }

    fn render_card_file(&self, index: usize, change: &FileChange, thread: &ThreadSnapshot, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let palette = ::theme::palette(cx);
        let hover = palette.hover;
        let path = change.path.clone();
        let name = std::path::Path::new(&change.path).file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_else(|| change.path.clone());
        let shown = hub::relative_path(&change.path, &thread.cwd);
        let mut row = h_flex()
            .id(SharedString::from(format!("edit-card-file-{index}")))
            .h(px(32.))
            .px(px(10.))
            .gap(px(8.))
            .items_center()
            .cursor_pointer()
            .text_size(ui::synara::ui_size(cx))
            .text_color(palette.text_soft)
            .hover(move |row| row.bg(hover))
            .child(ui::mirai_icon("file-code").text_color(palette.text_muted))
            .child(div().flex_1().min_w_0().truncate().child(name))
            .child(line_counts(change.added, change.removed, cx))
            .tooltip(move |window, cx| gpui_kit::component::tooltip::Tooltip::new(shown.clone()).build(window, cx))
            .on_click(cx.listener(move |this, _, window, cx| this.open_reference(&path, window, cx)));
        if index > 0 {
            row = row.border_t_1().border_color(palette.line);
        }
        row
    }

    fn render_card_diff(&self, change: &FileChange, cx: &App) -> Div {
        let palette = ::theme::palette(cx);
        v_flex()
            .w_full()
            .py_1()
            .border_t_1()
            .border_color(palette.line)
            .font_family(cx.theme().mono_font_family.clone())
            .text_size(ui::synara::ui_sm_size(cx))
            .line_height(px(20.))
            .children(change.lines.iter().filter(|(kind, _)| matches!(kind, DiffLineKind::Added | DiffLineKind::Removed)).take(PREVIEW_LINES).map(|(kind, text)| diff_line(kind, text, true, cx)))
    }

    fn render_card_foot(&self, thread: &ThreadSnapshot, size: CardSize, cx: &mut Context<Self>) -> Div {
        let confirming = self.pending_revert.as_deref() == Some(revert_all_key(&thread.id).as_str());
        let paths: Vec<String> = thread.changes.iter().map(|change| change.path.clone()).collect();
        let (undo_id, keep_id) = (thread.id.clone(), thread.id.clone());
        let undo = Button::new("edit-card-undo")
            .ghost()
            .small()
            .label(if confirming { "Click again to undo" } else { "Undo" })
            .tooltip("Put every file back as it was before the thread (git checkpoint, else the last commit)")
            .on_click(cx.listener(move |this, _, _, cx| this.revert_all_files(paths.clone(), undo_id.clone(), cx)));
        let keep = Button::new("edit-card-keep").primary().small().icon(ui::mirai_icon("check")).label("Keep").on_click(cx.listener(move |_, _, _, cx| {
            KEPT.with(|kept| kept.borrow_mut().insert(keep_id.clone(), size));
            cx.notify();
        }));
        h_flex().w_full().p(px(6.)).gap(px(6.)).justify_end().border_t_1().border_color(::theme::palette(cx).line).child(undo).child(self.review_button(cx)).child(keep)
    }

    fn review_button(&self, cx: &mut Context<Self>) -> Button {
        Button::new("edit-card-review").ghost().small().label("Review").tooltip("Open the changes view").on_click(cx.listener(|this, _, _, cx| {
            this.show_changes = true;
            cx.notify();
        }))
    }

    fn render_kept_card(&self, (files, added, removed): CardSize, cx: &mut Context<Self>) -> Div {
        let palette = ::theme::palette(cx);
        let label = if files == 1 { "Kept 1 file".to_string() } else { format!("Kept {files} files") };
        ui::chat_card(cx).child(
            h_flex()
                .h(px(32.))
                .pl(px(10.))
                .pr(px(4.))
                .gap(px(8.))
                .items_center()
                .text_size(ui::synara::ui_size(cx))
                .text_color(palette.text_soft)
                .child(ui::mirai_icon("check").text_color(palette.text_muted))
                .child(div().flex_1().min_w_0().truncate().child(label))
                .child(line_counts(added, removed, cx))
                .child(self.review_button(cx)),
        )
    }
}
