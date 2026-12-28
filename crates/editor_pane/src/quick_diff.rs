//! Quick diff, like VS Code's dirty diff: click a git mark in the gutter (or Alt+F3) to see the lines HEAD
//! had there, step through the changes and revert one. A revert edits the buffer, so Ctrl+Z brings it back.
//! Alt+F5 / Shift+Alt+F5 only move the cursor between changes.

use std::ops::Range;

use gpui_component::input::RopeExt as _;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{ActiveTheme as _, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use lsp_types::Position;

use crate::EditorPane;
use crate::git_marks::{Hunk, MarkKind};

/// Clicks this far right of the editor's left edge land on the git mark strip (3 px strip, 4 px gap).
const GUTTER_HIT_WIDTH: f32 = 10.;
/// A deletion mark is a thin line between two rows: clicks this close to it count.
const BOUNDARY_HIT: f32 = 5.;
/// Old lines shown in the popup before "N more lines".
const MAX_OLD_LINES: usize = 12;
const HEADER_HEIGHT: f32 = 28.;

/// The open change popup: which editor, which hunk of that file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ChangePeek {
    editor_id: EntityId,
    hunk: usize,
}

/// The line a change belongs to: its first line, or for a deletion the line above the gap.
pub(crate) fn anchor_line(hunk: &Hunk) -> usize {
    match hunk.kind {
        MarkKind::Deleted => hunk.first_line.saturating_sub(1),
        _ => hunk.first_line,
    }
}

/// The change that covers `line`; a deletion counts for the line above the gap.
pub(crate) fn hunk_at_line(hunks: &[Hunk], line: usize) -> Option<usize> {
    let covers = |hunk: &Hunk| hunk.kind != MarkKind::Deleted && hunk.first_line <= line && line < hunk.first_line + hunk.line_count;
    hunks.iter().position(covers).or_else(|| hunks.iter().position(|hunk| hunk.kind == MarkKind::Deleted && anchor_line(hunk) == line))
}

/// The next change after `line` (or the previous one before it), wrapping at the file's ends.
pub(crate) fn next_hunk(hunks: &[Hunk], line: usize, forward: bool) -> Option<usize> {
    if hunks.is_empty() {
        return None;
    }
    let mut order: Vec<usize> = (0..hunks.len()).collect();
    order.sort_by_key(|&index| anchor_line(&hunks[index]));
    let found = if forward {
        order.iter().find(|&&index| anchor_line(&hunks[index]) > line).or(order.first())
    } else {
        order.iter().rev().find(|&&index| anchor_line(&hunks[index]) < line).or(order.last())
    };
    found.copied()
}

/// The HEAD lines a change replaced, each with its line ending.
pub(crate) fn old_lines<'a>(head: &'a str, hunk: &Hunk) -> Vec<&'a str> {
    head.split_inclusive('\n').skip(hunk.old_start).take(hunk.old_count).collect()
}

/// The edit that puts HEAD's lines back for one change: (byte range of `text` to replace, new text).
pub(crate) fn revert_edit(text: &str, head: &str, hunk: &Hunk) -> (Range<usize>, String) {
    let mut starts = vec![0];
    starts.extend(text.match_indices('\n').map(|(index, _)| index + 1));
    let offset_of = |line: usize| starts.get(line).copied().unwrap_or(text.len());
    let start = offset_of(hunk.first_line);
    let end = if hunk.kind == MarkKind::Deleted { start } else { offset_of(hunk.first_line + hunk.line_count) };
    let mut old: String = old_lines(head, hunk).concat();
    // Putting lines back after a last line that has no line break: the break goes first.
    if hunk.kind == MarkKind::Deleted && start == text.len() && !text.is_empty() && !text.ends_with('\n') {
        if old.ends_with('\n') {
            old.pop();
            if old.ends_with('\r') {
                old.pop();
            }
        }
        old.insert(0, '\n');
    }
    // Keep the buffer's own line endings.
    if text.contains("\r\n") {
        old = old.replace("\r\n", "\n").replace('\n', "\r\n");
    }
    (start..end, old)
}

fn describe(hunk: &Hunk) -> String {
    let lines = |count: usize| if count == 1 { "1 line".to_string() } else { format!("{count} lines") };
    match hunk.kind {
        MarkKind::Added => format!("Added {}", lines(hunk.line_count)),
        MarkKind::Deleted => format!("Deleted {}", lines(hunk.old_count)),
        MarkKind::Modified => format!("Changed {}", lines(hunk.line_count.max(hunk.old_count))),
    }
}

impl EditorPane {
    /// The shown file's changes, when they match its current text.
    fn current_hunks(&self) -> Option<(usize, &[Hunk])> {
        let file = self.files.get(self.active)?;
        if file.read_only || file.markdown_view || file.is_media() {
            return None;
        }
        (file.git.hunks_revision == file.revision && !file.git.hunks.is_empty()).then_some((self.active, file.git.hunks.as_slice()))
    }

    /// Alt+F5 / Shift+Alt+F5 (`peek` false) and Alt+F3 / Shift+Alt+F3 (`peek` true).
    pub fn go_to_change(&mut self, forward: bool, peek: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some((index, hunks)) = self.current_hunks() else { return };
        let file = &self.files[index];
        let line = file.editor.read(cx).cursor_position().line as usize;
        // From inside an open popup's change, step from that change, not from the cursor.
        let from = match self.change_peek {
            Some(open) if peek && open.editor_id == file.editor.entity_id() && open.hunk < hunks.len() => anchor_line(&hunks[open.hunk]),
            _ => line,
        };
        let Some(target) = next_hunk(hunks, from, forward) else { return };
        let target_line = anchor_line(&hunks[target]) as u32;
        let editor_id = file.editor.entity_id();
        self.record_nav_position(cx);
        self.place_cursor(index, Position { line: target_line, character: 0 }, window, cx);
        if peek {
            self.change_peek = Some(ChangePeek { editor_id, hunk: target });
        }
        cx.notify();
    }

    /// Opens the popup for the change at the cursor, or the next one.
    pub fn show_change_at_cursor(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((index, hunks)) = self.current_hunks() else { return };
        let file = &self.files[index];
        let line = file.editor.read(cx).cursor_position().line as usize;
        match hunk_at_line(hunks, line) {
            Some(hunk) => {
                self.change_peek = Some(ChangePeek { editor_id: file.editor.entity_id(), hunk });
                cx.notify();
            }
            None => self.go_to_change(true, true, window, cx),
        }
    }

    pub fn close_change_peek(&mut self, cx: &mut Context<Self>) {
        if self.change_peek.take().is_some() {
            cx.notify();
        }
    }

    /// After the marks refresh: a popup past the last change closes.
    pub(crate) fn keep_change_peek_in_range(&mut self, editor_id: EntityId, hunk_count: usize, cx: &mut Context<Self>) {
        let Some(open) = self.change_peek.filter(|open| open.editor_id == editor_id) else { return };
        if hunk_count == 0 {
            self.change_peek = None;
        } else if open.hunk >= hunk_count {
            self.change_peek = Some(ChangePeek { hunk: hunk_count - 1, ..open });
        }
        cx.notify();
    }

    /// "Revert Change" in the editor menu: the change at the cursor.
    pub fn revert_change_at_cursor(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((index, hunks)) = self.current_hunks() else { return };
        let line = self.files[index].editor.read(cx).cursor_position().line as usize;
        if let Some(hunk) = hunk_at_line(hunks, line) {
            self.revert_hunk(hunk, window, cx);
        }
    }

    /// Puts HEAD's lines back for one change of the shown file, as one undoable edit.
    fn revert_hunk(&mut self, hunk_index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some((index, hunks)) = self.current_hunks() else { return };
        let Some(hunk) = hunks.get(hunk_index).copied() else { return };
        let file = &self.files[index];
        let Some(head) = file.git.head.clone() else { return };
        let (editor, editor_id) = (file.editor.clone(), file.editor.entity_id());
        let text = editor.read(cx).value().to_string();
        let (range, old) = revert_edit(&text, &head, &hunk);
        let cursor = range.start;
        editor.update(cx, |state, cx| {
            state.set_selected_range(range, cx);
            state.replace(old, window, cx);
            state.set_selected_range(cursor..cursor, cx);
            state.focus(window, cx);
        });
        self.change_peek = None;
        self.refresh_git_marks(editor_id, std::time::Duration::from_millis(50), cx);
        cx.notify();
    }

    /// A click on the git mark strip opens (or closes) that change's popup. Runs in the capture phase,
    /// so the editor does not also move the cursor.
    pub(crate) fn on_gutter_mouse_down(&mut self, event: &MouseDownEvent, cx: &mut Context<Self>) {
        if event.button != MouseButton::Left {
            return;
        }
        let area = self.text_area.get();
        let x = f32::from(event.position.x - area.left());
        if !(0. ..=GUTTER_HIT_WIDTH).contains(&x) {
            return;
        }
        let Some((index, hunks)) = self.current_hunks() else { return };
        let file = &self.files[index];
        let state = file.editor.read(cx);
        let y = event.position.y;
        let line_top = |line: usize| state.range_to_bounds(&(state.text().line_start_offset(line)..state.text().line_start_offset(line))).map(|bounds| bounds.top());
        let line_bottom = |line: usize| {
            let end = state.text().line_end_offset(line);
            state.range_to_bounds(&(end..end)).map(|bounds| bounds.bottom())
        };
        let hit = hunks.iter().position(|hunk| match hunk.kind {
            MarkKind::Deleted => {
                let boundary = if hunk.first_line == 0 { line_top(0) } else { line_bottom(hunk.first_line - 1) };
                boundary.is_some_and(|boundary| (f32::from(y) - f32::from(boundary)).abs() <= BOUNDARY_HIT)
            }
            _ => match (line_top(hunk.first_line), line_bottom(hunk.first_line + hunk.line_count.max(1) - 1)) {
                (Some(top), Some(bottom)) => y >= top && y <= bottom,
                _ => false,
            },
        });
        let Some(hunk) = hit else { return };
        let peek = ChangePeek { editor_id: file.editor.entity_id(), hunk };
        self.change_peek = if self.change_peek == Some(peek) { None } else { Some(peek) };
        cx.stop_propagation();
        cx.notify();
    }

    /// The popup under the change: what it was at HEAD, with previous / next / revert / close.
    pub(crate) fn render_change_peek(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let open = self.change_peek?;
        let (index, hunks) = self.current_hunks()?;
        let file = &self.files[index];
        if file.editor.entity_id() != open.editor_id {
            return None;
        }
        let hunk = *hunks.get(open.hunk)?;
        let total = hunks.len();
        let position = hunks.iter().filter(|other| anchor_line(other) < anchor_line(&hunk)).count() + 1;
        let area = self.text_area.get();
        let state = file.editor.read(cx);
        let top = match hunk.kind {
            MarkKind::Deleted if hunk.first_line == 0 => {
                let start = state.text().line_start_offset(0);
                state.range_to_bounds(&(start..start))?.top()
            }
            kind => {
                let last = if kind == MarkKind::Deleted { hunk.first_line - 1 } else { hunk.first_line + hunk.line_count.max(1) - 1 };
                let end = state.text().line_end_offset(last);
                state.range_to_bounds(&(end..end))?.bottom()
            }
        };
        if top < area.top() || top > area.bottom() {
            return None;
        }
        let theme = cx.theme();
        let head = file.git.head.clone();
        let old: Vec<String> = head.as_deref().map(|head| old_lines(head, &hunk).into_iter().map(|line| line.trim_end_matches(['\n', '\r']).to_string()).collect()).unwrap_or_default();
        let hidden = old.len().saturating_sub(MAX_OLD_LINES);
        let body = if head.is_none() {
            div().px_3().py_1p5().text_size(ui::kit::tokens::text_ui_sm(cx)).text_color(theme.muted_foreground).child("This file is not committed yet, so there is nothing to revert to.").into_any_element()
        } else if old.is_empty() {
            div().px_3().py_1p5().text_size(ui::kit::tokens::text_ui_sm(cx)).text_color(theme.muted_foreground).child("These lines are new. Revert removes them.").into_any_element()
        } else {
            v_flex()
                .py_1()
                .font_family(theme::CODE_FONT)
                .text_size(px(theme::CODE_FONT_SIZE))
                .children(old.iter().take(MAX_OLD_LINES).map(|line| {
                    div().w_full().px_3().bg(theme.danger.opacity(0.12)).text_color(theme.foreground).whitespace_nowrap().overflow_hidden().child(if line.is_empty() { " ".to_string() } else { line.clone() })
                }))
                .when(hidden > 0, |list| list.child(div().px_3().pt_1().text_size(ui::kit::tokens::text_ui_sm(cx)).text_color(theme.muted_foreground).child(format!("{hidden} more lines"))))
                .into_any_element()
        };
        let can_revert = head.is_some();
        let header = h_flex()
            .h(px(HEADER_HEIGHT))
            .px_2()
            .gap_1()
            .items_center()
            .border_b_1()
            .border_color(theme.border)
            .text_size(ui::kit::tokens::text_ui_sm(cx))
            .child(div().flex_none().text_color(theme.foreground).child(format!("Change {position} of {total}")))
            .child(div().flex_1().min_w_0().truncate().text_color(theme.muted_foreground).child(describe(&hunk)))
            .child(Button::new("quick-diff-previous").ghost().xsmall().icon(ui::mirai_icon("arrow-up")).tooltip("Previous change (Shift+Alt+F3)").on_click(cx.listener(|this, _, window, cx| this.go_to_change(false, true, window, cx))))
            .child(Button::new("quick-diff-next").ghost().xsmall().icon(ui::mirai_icon("arrow-down")).tooltip("Next change (Alt+F3)").on_click(cx.listener(|this, _, window, cx| this.go_to_change(true, true, window, cx))))
            .when(can_revert, |row| {
                row.child(Button::new("quick-diff-revert").ghost().xsmall().icon(ui::mirai_icon("undo")).label("Revert").tooltip("Put back what HEAD has here (Ctrl+Z undoes it)").on_click(cx.listener(move |this, _, window, cx| this.revert_hunk(open.hunk, window, cx))))
            })
            .child(Button::new("quick-diff-close").ghost().xsmall().icon(ui::mirai_icon("close")).tooltip("Close (Esc)").on_click(cx.listener(|this, _, _, cx| this.close_change_peek(cx))));
        let edge = match hunk.kind {
            MarkKind::Added => theme.success,
            MarkKind::Modified => theme.warning,
            MarkKind::Deleted => theme.danger,
        };
        let panel = v_flex()
            .id("quick-diff-peek")
            .absolute()
            .left_0()
            .right_0()
            .top(top - area.origin.y)
            .occlude()
            .bg(theme.background)
            .border_t_2()
            .border_b_1()
            .border_color(edge)
            .shadow_md()
            .child(header)
            .child(body);
        Some(panel.into_any_element())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hunk(kind: MarkKind, first_line: usize, line_count: usize, old_start: usize, old_count: usize) -> Hunk {
        Hunk { kind, first_line, line_count, old_start, old_count }
    }

    const HEAD: &str = "one\ntwo\nthree\nfour\n";

    #[::core::prelude::v1::test]
    fn revert_modified_puts_old_lines_back() {
        let text = "one\nTWO\nthree\nfour\n";
        let (range, old) = revert_edit(text, HEAD, &hunk(MarkKind::Modified, 1, 1, 1, 1));
        assert_eq!(range, 4..8);
        assert_eq!(old, "two\n");
    }

    #[::core::prelude::v1::test]
    fn revert_added_removes_the_lines() {
        let text = "one\nnew\nnewer\ntwo\nthree\nfour\n";
        let (range, old) = revert_edit(text, HEAD, &hunk(MarkKind::Added, 1, 2, 1, 0));
        assert_eq!(&text[range], "new\nnewer\n");
        assert_eq!(old, "");
    }

    #[::core::prelude::v1::test]
    fn revert_deleted_inserts_before_the_next_line() {
        let text = "one\nfour\n";
        let (range, old) = revert_edit(text, HEAD, &hunk(MarkKind::Deleted, 1, 0, 1, 2));
        assert_eq!(range, 4..4);
        assert_eq!(old, "two\nthree\n");
    }

    #[::core::prelude::v1::test]
    fn revert_deleted_at_end_without_line_break() {
        let text = "one\ntwo";
        let (range, old) = revert_edit(text, HEAD, &hunk(MarkKind::Deleted, 2, 0, 2, 2));
        assert_eq!(range, 7..7);
        assert_eq!(old, "\nthree\nfour");
    }

    #[::core::prelude::v1::test]
    fn revert_keeps_crlf_line_endings() {
        let text = "one\r\nTWO\r\nthree\r\nfour\r\n";
        let (range, old) = revert_edit(text, HEAD, &hunk(MarkKind::Modified, 1, 1, 1, 1));
        assert_eq!(&text[range], "TWO\r\n");
        assert_eq!(old, "two\r\n");
    }

    #[::core::prelude::v1::test]
    fn cursor_line_finds_its_change() {
        let hunks = [hunk(MarkKind::Modified, 2, 3, 2, 3), hunk(MarkKind::Deleted, 8, 0, 8, 1)];
        assert_eq!(hunk_at_line(&hunks, 3), Some(0));
        assert_eq!(hunk_at_line(&hunks, 7), Some(1));
        assert_eq!(hunk_at_line(&hunks, 5), None);
    }

    #[::core::prelude::v1::test]
    fn next_and_previous_change_wrap() {
        let hunks = [hunk(MarkKind::Added, 10, 1, 9, 0), hunk(MarkKind::Modified, 2, 1, 2, 1)];
        assert_eq!(next_hunk(&hunks, 0, true), Some(1));
        assert_eq!(next_hunk(&hunks, 2, true), Some(0));
        assert_eq!(next_hunk(&hunks, 10, true), Some(1));
        assert_eq!(next_hunk(&hunks, 10, false), Some(1));
        assert_eq!(next_hunk(&hunks, 2, false), Some(0));
        assert_eq!(next_hunk(&[], 0, true), None);
    }
}
