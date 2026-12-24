//! The picked file's diff as a virtual list: a head per block (line, function, Undo and Keep), its lines in one
//! column or side by side, and your notes between them. A click on a line's number starts a note.

use std::ops::Range;
use std::rc::Rc;

use gpui_kit::component::input::Input;
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use office::side_by_side::{Line, RowKind, SideRow};

use super::blocks::{DiffRow, Half, diff_rows};
use super::state::{LoadedDiff, NoteTarget};
use super::{ReviewData, same_file};
use crate::MmwmWindow;
use crate::data::shown::ChangeRow;
use crate::kit::{Sound, ghost_button, icon_button, ink_button, outline_button, play};
use crate::look;
use crate::window::regions::Region;

const LINE_HEIGHT: Pixels = px(20.);
const NUMBER_WIDTH: Pixels = px(44.);

#[derive(Clone, Copy, PartialEq)]
enum Side {
    Old,
    New,
}

fn side_color(side: Side, cx: &App) -> Hsla {
    if side == Side::Old { look::red(cx) } else { look::green(cx) }
}

/// The line's text, its changed parts marked stronger.
fn line_text(line: &Line, parts: &[Range<usize>], side: Side, cx: &App) -> StyledText {
    let mark = HighlightStyle { background_color: Some(side_color(side, cx).opacity(0.22)), ..Default::default() };
    let text = line.text.clone();
    let valid = parts.iter().filter(|part| text.is_char_boundary(part.start) && text.is_char_boundary(part.end) && part.start < part.end).map(|part| (part.clone(), mark)).collect::<Vec<_>>();
    StyledText::new(text).with_highlights(valid)
}

/// One side of a row: its sign and text on the side's colour, or an empty filler.
fn line_cell(line: Option<&Line>, parts: &[Range<usize>], changed: bool, side: Side, cx: &App) -> Div {
    let sign = match (changed && line.is_some(), side) {
        (false, _) => " ",
        (true, Side::Old) => "−",
        (true, Side::New) => "+",
    };
    h_flex()
        .flex_1()
        .min_w_0()
        .h_full()
        .gap(px(8.))
        .overflow_hidden()
        .when(changed && line.is_some(), |cell| cell.bg(side_color(side, cx).opacity(0.09)))
        .child(div().w(px(8.)).flex_none().text_color(look::muted(cx)).child(sign))
        .children(line.map(|line| div().min_w_0().whitespace_nowrap().child(line_text(line, parts, side, cx))))
}

fn number_cell(line: Option<&Line>, cx: &App) -> Div {
    let number = line.map(|line| line.number).filter(|&number| number > 0).map(|number| number.to_string()).unwrap_or_default();
    div().w(NUMBER_WIDTH).flex_none().pr(px(10.)).text_right().text_size(look::TEXT_NUMBER).text_color(look::muted(cx)).child(number)
}

impl MmwmWindow {
    fn refresh_diff_rows(&mut self, diff: &LoadedDiff, data: &ReviewData) {
        let notes: Vec<(usize, String)> = data.notes.iter().filter(|note| same_file(&note.path, &diff.key.path)).map(|note| (note.end_line, note.id.clone())).collect();
        let noting = self.review.noting.as_ref().filter(|noting| noting.path == diff.key.path).map(|noting| noting.line);
        let undone = self.review.undone.iter().filter(|block| block.path == diff.key.path).count();
        self.review.show_rows(diff_rows(&diff.rows, &diff.blocks, undone, self.review.side_by_side, &notes, noting));
    }

    pub(super) fn render_diff(&mut self, data: &ReviewData, file: &ChangeRow, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let head = self.diff_head(file, cx);
        let loaded = self.review.diff.clone().filter(|diff| diff.key.path == file.path);
        let body = match loaded {
            None => v_flex().flex_1().items_center().justify_center().child(look::small("Reading the file", cx)).into_any_element(),
            Some(diff) => {
                self.refresh_diff_rows(&diff, data);
                let thread_id = data.thread_id.clone();
                let list = list(self.review.list.clone(), cx.processor(move |this: &mut Self, row: usize, _, cx| this.render_diff_row(&thread_id, &diff, row, cx))).size_full();
                div().relative().flex_1().min_h_0().font_family(look::mono(cx)).text_size(look::TEXT_CODE).child(list).vertical_scrollbar(&self.review.list).into_any_element()
            }
        };
        v_flex().flex_1().min_w_0().h_full().child(head).child(body)
    }

    fn diff_head(&self, file: &ChangeRow, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let mode = |id: &'static str, label: &'static str, side_by_side: bool, cx: &mut Context<Self>| {
            let active = self.review.side_by_side == side_by_side;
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
                    play(Sound::TabSwitch);
                    this.review.side_by_side = side_by_side;
                    this.save_layout(cx);
                    this.redraw(Region::Page, cx);
                }))
        };
        h_flex()
            .h(px(40.))
            .flex_none()
            .px(px(20.))
            .gap(px(4.))
            .items_center()
            .border_b_1()
            .border_color(look::hairline(cx))
            .child(look::code(file.path.replace('\\', "/"), look::muted(cx), cx).flex_1().min_w_0().truncate())
            .child(mode("mmwm-review-unified", "Unified", false, cx))
            .child(mode("mmwm-review-side", "Side by side", true, cx))
    }

    fn render_diff_row(&self, thread_id: &str, diff: &Rc<LoadedDiff>, row: usize, cx: &mut Context<Self>) -> AnyElement {
        match self.review.rows.get(row) {
            Some(DiffRow::Undone(index)) => self.undone_head(&diff.key.path, *index, cx),
            Some(DiffRow::Head(index)) => self.block_head(diff, *index, cx),
            Some(DiffRow::Line(index, half)) => diff.rows.get(*index).map(|line| self.diff_line(&diff.key.path, row, line, *half, cx)).unwrap_or_else(|| div().into_any_element()),
            Some(DiffRow::Note(note_id)) => self.note_row(thread_id, note_id, cx),
            Some(DiffRow::NoteEditor) => self.note_editor(thread_id, cx),
            None => div().into_any_element(),
        }
    }

    fn head_row(&self, line: usize, name: &str, cx: &App) -> Div {
        h_flex()
            .w_full()
            .h(px(36.))
            .mt(px(8.))
            .pl(px(20.))
            .pr(px(12.))
            .gap(px(12.))
            .items_center()
            .bg(look::soft_fill(cx))
            .when(line > 0, |row| row.child(look::number(format!("Line {line}"), look::muted(cx), cx)))
            .child(div().flex_1().min_w_0().truncate().text_color(look::muted(cx)).child(name.to_string()))
    }

    fn block_head(&self, diff: &Rc<LoadedDiff>, index: usize, cx: &mut Context<Self>) -> AnyElement {
        let Some(block) = diff.blocks.get(index) else { return div().into_any_element() };
        let group = SharedString::from(format!("mmwm-block-{index}"));
        let kept = self.review.kept.contains(&self.block_patch(diff, index).unwrap_or_default());
        let undo_diff = diff.clone();
        let undo = diff.repo.is_some().then(|| {
            ghost_button(("mmwm-block-undo", index), "undo", "Undo", cx).on_click(cx.listener(move |this, _, _, cx| this.undo_block(undo_diff.clone(), index, cx)))
        });
        let keep_diff = diff.clone();
        let keep = outline_button(("mmwm-block-keep", index), "Keep", cx).on_click(cx.listener(move |this, _, _, cx| this.keep_block(&keep_diff, index, cx)));
        let actions = h_flex().gap(px(4.)).invisible().group_hover(group.clone(), |style| style.visible()).children(undo).child(keep);
        let head = self.head_row(block.line, &block.name, cx).group(group);
        if kept { head.child(look::number("Kept", look::green(cx), cx)).into_any_element() } else { head.child(actions).into_any_element() }
    }

    fn undone_head(&self, path: &str, index: usize, cx: &mut Context<Self>) -> AnyElement {
        let Some(block) = self.review.undone.iter().filter(|block| block.path == path).nth(index).cloned() else { return div().into_any_element() };
        let head = self.head_row(block.line, &block.name, cx).child(look::number("Undone", look::muted(cx), cx));
        let put_back = outline_button(("mmwm-block-put-back", index), "Put back", cx).on_click(cx.listener(move |this, _, _, cx| this.put_block_back(block.clone(), cx)));
        head.child(put_back).into_any_element()
    }

    fn diff_line(&self, path: &str, row: usize, line: &SideRow, half: Half, cx: &mut Context<Self>) -> AnyElement {
        let changed = line.kind != RowKind::Same;
        let (left, right) = (line.left.as_ref(), line.right.as_ref());
        let target = right.filter(|line| line.number > 0 && half != Half::Old).map(|line| NoteTarget { path: path.to_string(), line: line.number, excerpt: line.text.clone() });
        let new_number = number_cell(right.filter(|_| half != Half::Old), cx).id(("mmwm-diff-number", row)).when_some(target, |cell, target| {
            let hover = look::selected_fill(cx);
            cell.cursor_pointer().hover(move |style| style.bg(hover)).on_click(cx.listener(move |this, _, window, cx| this.start_line_note(target.clone(), window, cx)))
        });
        let shown = h_flex().w_full().h(LINE_HEIGHT).items_center();
        let shown = match half {
            Half::Both => shown.child(number_cell(left, cx)).child(line_cell(left, &line.left_parts, changed, Side::Old, cx)).child(new_number).child(line_cell(right, &line.right_parts, changed, Side::New, cx)),
            Half::Old => shown.child(number_cell(left, cx)).child(new_number).child(line_cell(left, &line.left_parts, true, Side::Old, cx)),
            Half::New => shown.child(number_cell(left.filter(|_| !changed), cx)).child(new_number).child(line_cell(right, &line.right_parts, changed, Side::New, cx)),
        };
        shown.into_any_element()
    }

    fn note_row(&self, thread_id: &str, note_id: &str, cx: &mut Context<Self>) -> AnyElement {
        let note = self.hub.read().thread(thread_id).and_then(|thread| thread.review_notes.iter().find(|note| note.id == note_id).cloned());
        let Some(note) = note else { return div().into_any_element() };
        let (thread_id, note_id) = (thread_id.to_string(), note.id.clone());
        let remove = icon_button(SharedString::from(format!("mmwm-note-remove-{note_id}")), "close", "Remove the note", 22., cx).on_click(cx.listener(move |this, _, _, cx| this.remove_line_note(&thread_id, &note_id, cx)));
        self.note_frame(cx)
            .child(ui::mirai_icon("message").size(px(13.)).text_color(look::amber(cx)))
            .child(div().flex_1().min_w_0().child(note.text))
            .child(look::number("your note", look::muted(cx), cx))
            .child(remove)
            .into_any_element()
    }

    fn note_frame(&self, cx: &App) -> Div {
        use gpui_kit::component::ActiveTheme as _;
        h_flex()
            .w_full()
            .min_h(px(40.))
            .pl(NUMBER_WIDTH * 2.)
            .pr(px(12.))
            .py(px(6.))
            .gap(px(10.))
            .items_center()
            .bg(look::soft_fill(cx))
            .font_family(cx.theme().font_family.clone())
            .text_size(look::TEXT_UI)
    }

    fn note_editor(&self, thread_id: &str, cx: &mut Context<Self>) -> AnyElement {
        let thread_id = thread_id.to_string();
        let add = ink_button("mmwm-note-add", "Add note", cx).on_click(cx.listener(move |this, _, window, cx| this.add_line_note(thread_id.clone(), window, cx)));
        let cancel = icon_button("mmwm-note-cancel", "close", "Cancel", 24., cx).on_click(cx.listener(|this, _, _, cx| {
            this.review.noting = None;
            this.redraw(Region::Page, cx);
        }));
        self.note_frame(cx).child(div().flex_1().min_w_0().child(Input::new(&self.review.line_note))).child(add).child(cancel).into_any_element()
    }
}
