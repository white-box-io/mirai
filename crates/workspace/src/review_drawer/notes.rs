//! Notes on changed blocks in the review drawer: "Note" (or `n`) on a block opens a small input under it; saved
//! notes stay on the thread (they survive a restart) and go to the agent with "Send feedback".

use agent::review_notes::{NoteSide, ReviewNote, notes_prompt};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::{Sizable as _, h_flex, v_flex};
use gpui_kit::*;
use hub::HubCall;
use office::hunks::Hunk;

use super::ReviewView;
use crate::settings_kit::CONTROL_HEIGHT;

const EXCERPT_LINES: usize = 12;

/// Does `note` sit on this block of `path`?
fn note_on(note: &ReviewNote, path: &str, hunk: &Hunk) -> bool {
    note.path == path && note.start_line == hunk.new_start
}

fn new_note_id() -> String {
    let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|time| time.as_nanos()).unwrap_or_default();
    format!("note-{nanos:x}")
}

/// A note for one block: its new-side lines (or the removed lines, for a pure removal) as the excerpt.
pub(super) fn note_for(path: &str, hunk: &Hunk, text: String) -> ReviewNote {
    let (lines, side) = if hunk.new_lines.is_empty() { (&hunk.old_lines, NoteSide::Old) } else { (&hunk.new_lines, NoteSide::New) };
    let end_line = hunk.new_start + hunk.new_lines.len().max(1) - 1;
    let excerpt = lines.iter().take(EXCERPT_LINES).cloned().collect::<Vec<_>>().join("\n");
    ReviewNote { id: new_note_id(), path: path.to_string(), side, start_line: hunk.new_start, end_line, excerpt, text }
}

/// One message for the agent: the notes first, then the rejected blocks and the general note.
pub(super) fn combined_feedback(notes: &[ReviewNote], rejection_message: Option<String>) -> Option<String> {
    let mut parts = Vec::new();
    if !notes.is_empty() {
        parts.push(notes_prompt(notes));
    }
    parts.extend(rejection_message);
    (!parts.is_empty()).then(|| parts.join("\n\n"))
}

impl ReviewView {
    pub(super) fn notes_input(window: &mut Window, cx: &mut Context<Self>) -> Entity<InputState> {
        let input = cx.new(|cx| InputState::new(window, cx).placeholder("What should the agent change here?"));
        cx.subscribe_in(&input, window, |this, _, event: &InputEvent, window, cx| {
            if let InputEvent::PressEnter { .. } = event {
                this.save_block_note(window, cx);
            }
        })
        .detach();
        input
    }

    pub(super) fn start_block_note(&mut self, file_index: usize, hunk_index: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.editing_note = Some((file_index, hunk_index));
        self.block_note.update(cx, |input, cx| {
            input.set_value("", window, cx);
            input.focus(window, cx);
        });
        cx.notify();
    }

    fn cancel_block_note(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.editing_note = None;
        window.focus(&self.focus_handle, cx);
        cx.notify();
    }

    fn save_block_note(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((file_index, hunk_index)) = self.editing_note else { return };
        let text = self.block_note.read(cx).value().trim().to_string();
        let Some(file) = self.files.get(file_index) else { return };
        let Some(hunk) = file.hunks.get(hunk_index) else { return };
        if !text.is_empty() {
            let note = note_for(&file.path, hunk, text);
            self.hub.send(HubCall::ReviewNoteAdd { thread_id: self.thread_id.clone(), note: note.clone() });
            self.notes.push(note);
        }
        self.cancel_block_note(window, cx);
    }

    fn remove_note(&mut self, note_id: String, cx: &mut Context<Self>) {
        self.notes.retain(|note| note.id != note_id);
        self.hub.send(HubCall::ReviewNoteRemove { thread_id: self.thread_id.clone(), note_id });
        cx.notify();
    }

    pub(super) fn typing_note(&self, window: &Window, cx: &App) -> bool {
        self.editing_note.is_some() && self.block_note.read(cx).focus_handle(cx).is_focused(window)
    }

    /// The notes under a block, and the input when this block is being noted.
    pub(super) fn render_block_notes(&self, row: usize, file_index: usize, hunk_index: usize, cx: &mut Context<Self>) -> Option<Div> {
        let palette = ::theme::palette(cx);
        let file = &self.files[file_index];
        let hunk = &file.hunks[hunk_index];
        let saved: Vec<&ReviewNote> = self.notes.iter().filter(|note| note_on(note, &file.path, hunk)).collect();
        let editing = self.editing_note == Some((file_index, hunk_index));
        if saved.is_empty() && !editing {
            return None;
        }
        let mut column = v_flex().gap_1().px_2().py_1().border_t_1().border_color(palette.line).bg(palette.recess);
        for (index, note) in saved.into_iter().enumerate() {
            let note_id = note.id.clone();
            column = column.child(
                h_flex()
                    .gap_2()
                    .items_start()
                    .text_size(ui::kit::tokens::text_ui_sm(cx))
                    .child(ui::mirai_icon("message").text_color(palette.text_muted))
                    .child(div().flex_1().min_w_0().child(note.text.clone()))
                    .child(
                        Button::new(SharedString::from(format!("review-note-remove-{row}-{index}")))
                            .ghost()
                            .xsmall()
                            .icon(ui::mirai_icon("close"))
                            .tooltip("Remove note")
                            .on_click(cx.listener(move |this, _, _, cx| this.remove_note(note_id.clone(), cx))),
                    ),
            );
        }
        if editing {
            column = column.child(
                h_flex()
                    .gap_1()
                    .items_center()
                    .child(div().flex_1().child(Input::new(&self.block_note).h(CONTROL_HEIGHT)))
                    .child(Button::new(("review-note-save", row)).outline().h(CONTROL_HEIGHT).label("Add").on_click(cx.listener(|this, _, window, cx| this.save_block_note(window, cx))))
                    .child(Button::new(("review-note-cancel", row)).ghost().h(CONTROL_HEIGHT).label("Cancel").on_click(cx.listener(|this, _, window, cx| this.cancel_block_note(window, cx)))),
            );
        }
        Some(column)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hunk(old: &[&str], new: &[&str], start: usize) -> Hunk {
        Hunk { old_lines: old.iter().map(|s| s.to_string()).collect(), new_lines: new.iter().map(|s| s.to_string()).collect(), new_start: start }
    }

    #[::core::prelude::v1::test]
    fn note_uses_new_lines_or_removed_lines() {
        let added = note_for("a.rs", &hunk(&["x"], &["y", "z"], 4), "fix".into());
        assert_eq!((added.start_line, added.end_line, added.side), (4, 5, NoteSide::New));
        assert_eq!(added.excerpt, "y\nz");
        let removed = note_for("a.rs", &hunk(&["gone"], &[], 7), "why".into());
        assert_eq!((removed.end_line, removed.side, removed.excerpt.as_str()), (7, NoteSide::Old, "gone"));
    }

    #[::core::prelude::v1::test]
    fn feedback_joins_notes_and_rejections() {
        let note = note_for("a.rs", &hunk(&[], &["y"], 1), "fix".into());
        let text = combined_feedback(&[note], Some("Rejected: a.rs line 3".into())).unwrap();
        assert!(text.starts_with("Review notes on your changes."));
        assert!(text.ends_with("Rejected: a.rs line 3"));
        assert_eq!(combined_feedback(&[], None), None);
    }
}
