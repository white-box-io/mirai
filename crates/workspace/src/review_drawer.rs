//! Hunk review of what a thread changed, stacked file by file: every changed block with Accept / Reject / Note.
//! Reject puts the block back to how the checkpoint (or HEAD, in the Uncommitted scope) had it (local file only;
//! nothing is ever uploaded). Rejections and notes go to the thread as one feedback message.

mod git_base;
mod notes;

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::kbd::Kbd;
use gpui_kit::component::input::{Textarea, TextareaState};
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::{ActiveTheme as _, Disableable as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use hub::{HubCall, HubHandle};
use office::hunks::{self, Hunk, Rejection};

use crate::MiraiWindow;
use crate::dialogs::dialog_button;
use crate::drawer::{Drawer, card, loading_note, meta_text, state_note};
use crate::settings_kit::{CONTROL_HEIGHT, segment, segment_track};

const MAX_LINES_SHOWN: usize = 10;
const NOTE_ROWS: usize = 2;

#[derive(Clone, Copy, PartialEq)]
enum Scope {
    LastTurn,
    WholeThread,
    /// Everything that differs from HEAD in the thread's repo, not only this thread's files.
    Uncommitted,
}

struct FileReview {
    path: String,
    shown_path: String,
    before: String,
    /// The checkpoint had this file (an empty file that existed is restored empty, not deleted).
    before_existed: bool,
    /// None when the file is missing on disk (the turn deleted it).
    now: Option<String>,
    hunks: Vec<Hunk>,
    accepted: Vec<Hunk>,
}

impl FileReview {
    fn is_accepted(&self, hunk: &Hunk) -> bool {
        self.accepted.iter().any(|accepted| accepted.same_change(hunk))
    }

    fn pending_indexes(&self) -> Vec<usize> {
        (0..self.hunks.len()).filter(|&index| !self.is_accepted(&self.hunks[index])).collect()
    }

    fn changed_counts(&self) -> (usize, usize) {
        let added = self.hunks.iter().map(|hunk| hunk.new_lines.len()).sum();
        let removed = self.hunks.iter().map(|hunk| hunk.old_lines.len()).sum();
        (added, removed)
    }
}

fn key_hint(key: &'static str) -> Kbd {
    Kbd::new(Keystroke::parse(key).unwrap_or_else(|_| Keystroke::parse("escape").expect("escape is a valid key")))
}

/// Files the thread touched with the text before (per scope) and now. Files without a checkpoint are counted, not listed.
fn load_files(paths: Vec<String>, cwd: String, thread_id: String, scope: Scope) -> (Vec<FileReview>, usize) {
    let mut files = Vec::new();
    let mut without_checkpoint = 0;
    let bases: Vec<(String, Option<office::git_checkpoints::BaseText>)> = match scope {
        Scope::Uncommitted => git_base::uncommitted_files(&cwd).into_iter().map(|(path, base)| (path, Some(base))).collect(),
        Scope::LastTurn => paths.into_iter().map(|path| { let base = office::git_checkpoints::base_before_last_turn(std::path::Path::new(&path), &thread_id); (path, base) }).collect(),
        Scope::WholeThread => paths.into_iter().map(|path| { let base = office::git_checkpoints::base_before_thread(std::path::Path::new(&path), &thread_id); (path, base) }).collect(),
    };
    for (path, before) in bases {
        let local = std::path::Path::new(&path);
        let Some(base) = before else {
            without_checkpoint += 1;
            continue;
        };
        let (before, before_existed) = (base.text, base.existed);
        let now = std::fs::read_to_string(local).ok();
        let changed = hunks::hunks_between(&before, now.as_deref().unwrap_or(""));
        if !changed.is_empty() {
            files.push(FileReview { shown_path: hub::relative_path(&path, &cwd), path, before, before_existed, now, hunks: changed, accepted: Vec::new() });
        }
    }
    (files, without_checkpoint)
}

struct ReviewView {
    hub: HubHandle,
    mirai: WeakEntity<MiraiWindow>,
    thread_id: String,
    cwd: String,
    paths: Vec<String>,
    scope: Scope,
    files: Vec<FileReview>,
    without_checkpoint: usize,
    loading: bool,
    cursor: usize,
    rejections: Vec<Rejection>,
    note: Entity<TextareaState>,
    /// Notes on single blocks, kept on the thread.
    notes: Vec<agent::review_notes::ReviewNote>,
    /// (file, hunk) whose note input is open.
    editing_note: Option<(usize, usize)>,
    block_note: Entity<gpui_kit::component::input::InputState>,
    focus_handle: FocusHandle,
    scroll: ScrollHandle,
    load_task: Option<Task<()>>,
}

impl ReviewView {
    fn new(hub: HubHandle, mirai: WeakEntity<MiraiWindow>, thread_id: String, cwd: String, paths: Vec<String>, notes: Vec<agent::review_notes::ReviewNote>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let note = cx.new(|cx| TextareaState::new(window, cx).rows(NOTE_ROWS).placeholder("Optional note for the agent"));
        let block_note = Self::notes_input(window, cx);
        let mut view = Self {
            hub,
            mirai,
            thread_id,
            cwd,
            paths,
            scope: Scope::LastTurn,
            files: Vec::new(),
            without_checkpoint: 0,
            loading: false,
            cursor: 0,
            rejections: Vec::new(),
            note,
            notes,
            editing_note: None,
            block_note,
            focus_handle: cx.focus_handle(),
            scroll: ScrollHandle::new(),
            load_task: None,
        };
        view.reload(window, cx);
        view
    }

    fn reload(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.loading = true;
        cx.notify();
        let (paths, cwd, thread_id, scope) = (self.paths.clone(), self.cwd.clone(), self.thread_id.clone(), self.scope);
        self.load_task = Some(cx.spawn_in(window, async move |this, cx| {
            let (files, without_checkpoint) = cx.background_executor().spawn(async move { load_files(paths, cwd, thread_id, scope) }).await;
            let _ = this.update(cx, |this, cx| {
                this.files = files;
                this.without_checkpoint = without_checkpoint;
                this.loading = false;
                this.cursor = 0;
                this.editing_note = None;
                cx.notify();
            });
        }));
    }

    fn set_scope(&mut self, scope: Scope, window: &mut Window, cx: &mut Context<Self>) {
        if self.scope != scope {
            self.scope = scope;
            self.reload(window, cx);
        }
    }

    /// (file, hunk) of every hunk row, top to bottom.
    fn rows(&self) -> Vec<(usize, usize)> {
        self.files.iter().enumerate().flat_map(|(file_index, file)| (0..file.hunks.len()).map(move |hunk_index| (file_index, hunk_index))).collect()
    }

    fn pending_count(&self) -> usize {
        self.files.iter().map(|file| file.pending_indexes().len()).sum()
    }

    fn move_cursor(&mut self, step: isize, cx: &mut Context<Self>) {
        let count = self.rows().len();
        if count > 0 {
            self.cursor = (self.cursor as isize + step).clamp(0, count as isize - 1) as usize;
            cx.notify();
        }
    }

    fn accept_at(&mut self, file_index: usize, hunk_index: usize, cx: &mut Context<Self>) {
        let file = &mut self.files[file_index];
        let hunk = file.hunks[hunk_index].clone();
        if !file.is_accepted(&hunk) {
            file.accepted.push(hunk);
        }
        cx.notify();
    }

    fn accept_all(&mut self, cx: &mut Context<Self>) {
        for file in &mut self.files {
            file.accepted = file.hunks.clone();
        }
        cx.notify();
    }

    /// Puts the given hunks of one file back to the checkpoint text. Refuses when the file changed since it was loaded.
    fn reject_in_file(&mut self, file_index: usize, indexes: Vec<usize>, cx: &mut Context<Self>) {
        let file = &mut self.files[file_index];
        let on_disk = std::fs::read_to_string(&file.path).ok();
        if on_disk != file.now {
            file.now = on_disk;
            file.hunks = hunks::hunks_between(&file.before, file.now.as_deref().unwrap_or(""));
            self.hub.read().notice = Some(format!("{} changed on disk, review reloaded", file.shown_path));
            cx.notify();
            return;
        }
        let reverted = hunks::reverted_file(&file.before, file.before_existed, file.now.as_deref(), &indexes);
        let written = match (&reverted, &file.now) {
            (Some(text), _) => std::fs::write(&file.path, text),
            (None, Some(_)) => std::fs::remove_file(&file.path),
            (None, None) => Ok(()),
        };
        if let Err(error) = written {
            self.hub.read().notice = Some(format!("could not revert {}: {error}", file.shown_path));
            return;
        }
        let rejected: Vec<Rejection> = indexes.iter().map(|&index| Rejection { path: file.shown_path.clone(), line_label: file.hunks[index].line_label() }).collect();
        file.now = reverted;
        file.hunks = hunks::hunks_between(&file.before, file.now.as_deref().unwrap_or(""));
        self.rejections.extend(rejected);
        self.files.retain(|file| !file.hunks.is_empty());
        self.cursor = self.cursor.min(self.rows().len().saturating_sub(1));
        cx.notify();
    }

    fn reject_at(&mut self, file_index: usize, hunk_index: usize, cx: &mut Context<Self>) {
        self.reject_in_file(file_index, vec![hunk_index], cx);
    }

    fn reject_all(&mut self, cx: &mut Context<Self>) {
        let mut file_index = 0;
        while file_index < self.files.len() {
            let pending = self.files[file_index].pending_indexes();
            let before_len = self.files.len();
            if !pending.is_empty() {
                self.reject_in_file(file_index, pending, cx);
            }
            if self.files.len() == before_len {
                file_index += 1;
            }
        }
    }

    fn send_feedback(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let note = self.note.read(cx).value().to_string();
        let Some(message) = notes::combined_feedback(&self.notes, hunks::feedback_message(&self.rejections, &note)) else { return };
        self.hub.send(HubCall::SendMessage { thread_id: self.thread_id.clone(), prompt: message });
        if !self.notes.is_empty() {
            self.hub.send(HubCall::ReviewNotesClear { thread_id: self.thread_id.clone() });
            self.notes.clear();
        }
        self.rejections.clear();
        self.note.update(cx, |note, cx| note.set_value("", window, cx));
        let _ = self.mirai.update(cx, |mirai, cx| mirai.close_drawer(cx));
    }

    fn typing(&self, window: &Window, cx: &App) -> bool {
        self.note.read(cx).focus_handle(cx).is_focused(window) || self.typing_note(window, cx)
    }

    fn on_key_down(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let modifiers = event.keystroke.modifiers;
        if modifiers.control || modifiers.alt || modifiers.platform || self.typing(window, cx) {
            return;
        }
        let rows = self.rows();
        let current = rows.get(self.cursor).copied();
        match event.keystroke.key.as_str() {
            "j" | "down" => self.move_cursor(1, cx),
            "k" | "up" => self.move_cursor(-1, cx),
            "a" => {
                if let Some((file_index, hunk_index)) = current {
                    self.accept_at(file_index, hunk_index, cx);
                    self.move_cursor(1, cx);
                }
            }
            "r" => {
                if let Some((file_index, hunk_index)) = current {
                    self.reject_at(file_index, hunk_index, cx);
                }
            }
            "n" => {
                if let Some((file_index, hunk_index)) = current {
                    self.start_block_note(file_index, hunk_index, window, cx);
                }
            }
            _ => return,
        }
        cx.stop_propagation();
    }

    fn render_lines(&self, lines: &[String], prefix: &'static str, color: Hsla, cx: &App) -> Div {
        let theme = cx.theme();
        let palette = ::theme::palette(cx);
        let fill = if prefix == "+" { palette.added_fill } else { palette.removed_fill };
        let mut block = v_flex().w_full().bg(fill).font_family(theme.mono_font_family.clone()).text_size(ui::kit::tokens::text_ui_sm(cx));
        for line in lines.iter().take(MAX_LINES_SHOWN) {
            block = block.child(h_flex().px_2().gap_2().child(div().flex_none().text_color(color).child(prefix)).child(div().flex_1().min_w_0().truncate().child(line.clone())));
        }
        if lines.len() > MAX_LINES_SHOWN {
            block = block.child(div().px_2().text_color(palette.text_muted).child(format!("{} more lines", lines.len() - MAX_LINES_SHOWN)));
        }
        block
    }

    fn render_hunk(&self, row: usize, file_index: usize, hunk_index: usize, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let palette = ::theme::palette(cx);
        let file = &self.files[file_index];
        let hunk = &file.hunks[hunk_index];
        let accepted = file.is_accepted(hunk);
        let selected = row == self.cursor;
        let note_button = Button::new(("review-note", row)).ghost().h(CONTROL_HEIGHT).icon(ui::mirai_icon("message")).tooltip("Add a note for the agent (n)").on_click(cx.listener(move |this, _, window, cx| this.start_block_note(file_index, hunk_index, window, cx)));
        let actions = if accepted {
            h_flex().gap_1().items_center().child(note_button).child(div().text_size(ui::kit::tokens::text_ui_sm(cx)).text_color(palette.green).child("Accepted")).into_any_element()
        } else {
            h_flex()
                .gap_1()
                .child(note_button)
                .child(Button::new(("review-accept", row)).outline().h(CONTROL_HEIGHT).label("Accept").on_click(cx.listener(move |this, _, _, cx| this.accept_at(file_index, hunk_index, cx))))
                .child(Button::new(("review-reject", row)).outline().h(CONTROL_HEIGHT).icon(ui::mirai_icon("undo")).label("Reject").on_click(cx.listener(move |this, _, _, cx| this.reject_at(file_index, hunk_index, cx))))
                .into_any_element()
        };
        card(cx)
            .id(("review-hunk", row))
            .mx_3()
            .my_1()
            .overflow_hidden()
            .when(selected, |hunk_card| hunk_card.border_color(palette.accent))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.cursor = row;
                cx.notify();
            }))
            .child(
                h_flex()
                    .px_2()
                    .py_1()
                    .gap_2()
                    .items_center()
                    .child(div().flex_1().min_w_0().truncate().text_size(ui::kit::tokens::text_ui_sm(cx)).text_color(palette.text_muted).child(format!("line {}", hunk.line_label())))
                    .child(actions),
            )
            .children((!hunk.old_lines.is_empty()).then(|| self.render_lines(&hunk.old_lines, "-", palette.red, cx)))
            .children((!hunk.new_lines.is_empty()).then(|| self.render_lines(&hunk.new_lines, "+", palette.green, cx)))
            .children(self.render_block_notes(row, file_index, hunk_index, cx))
    }

    fn render_file_header(&self, file_index: usize, cx: &App) -> impl IntoElement + use<> {
        let palette = ::theme::palette(cx);
        let file = &self.files[file_index];
        let (added, removed) = file.changed_counts();
        h_flex()
            .px_3()
            .pt_3()
            .pb_1()
            .gap_2()
            .items_center()
            .child(div().flex_1().min_w_0().truncate().text_size(ui::kit::tokens::text_ui(cx)).font_weight(FontWeight::MEDIUM).text_color(palette.text).child(file.shown_path.clone()))
            .child(meta_text(format!("+{added}"), cx).text_color(palette.green))
            .child(meta_text(format!("-{removed}"), cx).text_color(palette.red))
    }

    fn render_scope_bar(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let palette = ::theme::palette(cx);
        let current = self.scope;
        let scope_choice = |id: &'static str, label: &'static str, scope: Scope, cx: &mut Context<Self>| {
            segment(id, current == scope, cx).child(label).on_click(cx.listener(move |this, _, window, cx| this.set_scope(scope, window, cx)))
        };
        h_flex()
            .flex_none()
            .px_3()
            .py_2()
            .gap_2()
            .items_center()
            .border_b_1()
            .border_color(palette.line)
            .child(
                segment_track(cx)
                    .child(scope_choice("review-scope-last", "Last turn", Scope::LastTurn, cx))
                    .child(scope_choice("review-scope-thread", "Whole thread", Scope::WholeThread, cx))
                    .child(scope_choice("review-scope-git", "Uncommitted", Scope::Uncommitted, cx)),
            )
            .child(div().flex_1())
            .child(meta_text(format!("{} to review", self.pending_count()), cx))
    }

    fn render_empty(&self, cx: &mut Context<Self>) -> AnyElement {
        if self.loading {
            return loading_note("Loading\u{2026}", cx).size_full().into_any_element();
        }
        let text = if self.without_checkpoint > 0 {
            format!("No checkpoint to compare against for {} file(s). Review needs a git project with checkpoints on.", self.without_checkpoint)
        } else {
            "Nothing changed in this range.".to_string()
        };
        let reload = dialog_button("review-reload", "Reload").outline().on_click(cx.listener(|this, _, window, cx| this.reload(window, cx)));
        state_note("check-circle", text, Some(reload.into_any_element()), cx).size_full().into_any_element()
    }
}

impl Render for ReviewView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = ::theme::palette(cx);
        let mut list = v_flex().id("review-scroll").size_full().pb_2().overflow_y_scroll().track_scroll(&self.scroll);
        let mut row = 0;
        for file_index in 0..self.files.len() {
            list = list.child(self.render_file_header(file_index, cx));
            for hunk_index in 0..self.files[file_index].hunks.len() {
                list = list.child(self.render_hunk(row, file_index, hunk_index, cx));
                row += 1;
            }
        }
        let body = if self.files.is_empty() { self.render_empty(cx) } else { div().relative().size_full().child(list).vertical_scrollbar(&self.scroll).into_any_element() };
        let hints = h_flex()
            .gap_3()
            .text_size(ui::kit::tokens::text_ui_sm(cx))
            .text_color(palette.text_muted)
            .child(h_flex().gap_1().child(key_hint("j")).child(key_hint("k")).child("move"))
            .child(h_flex().gap_1().child(key_hint("a")).child("accept"))
            .child(h_flex().gap_1().child(key_hint("r")).child("reject"))
            .child(h_flex().gap_1().child(key_hint("n")).child("note"));
        v_flex()
            .id("review-root")
            .size_full()
            .track_focus(&self.focus_handle)
            .on_key_down(cx.listener(Self::on_key_down))
            .child(self.render_scope_bar(cx))
            .child(div().flex_1().min_h_0().child(body))
            .child(v_flex().flex_none().p_3().gap_2().border_t_1().border_color(palette.line).child(hints).child(Textarea::new(&self.note)))
    }
}

struct ReviewFooter {
    view: Entity<ReviewView>,
    _view_subscription: Subscription,
}

impl Render for ReviewFooter {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = ::theme::palette(cx);
        let (rejected, pending, noted) = {
            let view = self.view.read(cx);
            (view.rejections.len(), view.pending_count(), view.notes.len())
        };
        let summary = match noted {
            0 => format!("{rejected} rejected"),
            1 => format!("{rejected} rejected · 1 note"),
            count => format!("{rejected} rejected · {count} notes"),
        };
        let (accept_view, reject_view, send_view) = (self.view.clone(), self.view.clone(), self.view.clone());
        h_flex()
            .size_full()
            .px_4()
            .gap_2()
            .items_center()
            .child(div().flex_1().min_w_0().truncate().text_size(ui::kit::tokens::text_ui(cx)).text_color(palette.text_muted).child(summary))
            .child(dialog_button("review-accept-all", "Accept all").outline().disabled(pending == 0).on_click(move |_, _, cx| accept_view.update(cx, |view, cx| view.accept_all(cx))))
            .child(dialog_button("review-reject-all", "Reject all").danger().disabled(pending == 0).on_click(move |_, _, cx| reject_view.update(cx, |view, cx| view.reject_all(cx))))
            .child(dialog_button("review-send", "Send feedback").primary().disabled(rejected == 0 && noted == 0).on_click(move |_, window, cx| send_view.update(cx, |view, cx| view.send_feedback(window, cx))))
    }
}

impl MiraiWindow {
    /// Opens the hunk review for a thread's changed files. Local files only; nothing is uploaded.
    pub(crate) fn open_review_drawer(&mut self, thread_id: String, window: &mut Window, cx: &mut Context<Self>) {
        let (cwd, title, paths, notes) = {
            let hub = self.hub.read();
            let Some(thread) = hub.thread(&thread_id) else { return };
            let paths: Vec<String> = thread.files_touched.iter().filter(|path| !std::path::Path::new(path).is_dir()).cloned().collect();
            (thread.cwd.clone(), thread.title.clone(), paths, thread.review_notes.clone())
        };
        let (hub, mirai) = (self.hub.clone(), cx.entity().downgrade());
        let view = cx.new(|cx| ReviewView::new(hub, mirai, thread_id, cwd, paths, notes, window, cx));
        let footer = cx.new(|cx| ReviewFooter { view: view.clone(), _view_subscription: cx.observe(&view, |_, _, cx| cx.notify()) });
        let focus_handle = view.read(cx).focus_handle.clone();
        let drawer = Drawer::new("Review changes".into(), title, view.into(), cx).footer(footer.into());
        self.open_drawer(drawer, window, cx);
        window.focus(&focus_handle, cx);
    }
}
