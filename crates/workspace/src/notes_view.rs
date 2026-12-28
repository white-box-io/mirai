//! The Todo page's Notes tab: a list (pinned first) on the left, a markdown editor on the right.
//! Edits save as you type.

use gpui_kit::component::scroll::ScrollableElement as _;
use agent::todos::now_seconds;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{Input, InputEvent, InputState, Textarea, TextareaState};
use gpui_kit::component::text::TextView;
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use ui::kit::shell::icon_button::{held_icon_button, small_icon_button};
use ui::kit::tokens;

use crate::drawer::{list_row, meta_text, state_note};
use crate::settings_kit::CONTROL_HEIGHT;
use crate::sidebar::relative_time;
use crate::todo_view::TodoView;

const LIST_WIDTH: Pixels = px(240.);

pub(crate) struct NoteInputs {
    pub(crate) id: u64,
    title: Entity<InputState>,
    body: Entity<TextareaState>,
    preview: bool,
    _subscriptions: Vec<Subscription>,
}

impl NoteInputs {
    pub(crate) fn focus_handles(&self, cx: &App) -> Vec<FocusHandle> {
        vec![self.title.read(cx).focus_handle(cx), self.body.read(cx).focus_handle(cx)]
    }
}

impl TodoView {
    pub(crate) fn new_note(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let id = self.store.add_note("");
        self.persist();
        self.open_note(id, window, cx);
        if let Some(note) = self.note.as_ref() {
            let handle = note.title.read(cx).focus_handle(cx);
            window.focus(&handle, cx);
        }
    }

    pub(crate) fn open_note(&mut self, id: u64, window: &mut Window, cx: &mut Context<Self>) {
        self.flush_note_save();
        let Some(note) = self.store.note(id).cloned() else { return };
        let title = cx.new(|cx| InputState::new(window, cx).placeholder("Title").default_value(note.title.clone()));
        let body = cx.new(|cx| TextareaState::new(window, cx).auto_grow(12, 60).placeholder("Write in markdown").default_value(note.body.clone()));
        let subscriptions = vec![
            cx.subscribe_in(&title, window, move |this, input, event: &InputEvent, _, cx| {
                if matches!(event, InputEvent::Change) {
                    this.update_note(id, Some(input.read(cx).value().to_string()), None, cx);
                }
            }),
            cx.subscribe_in(&body, window, move |this, input, event: &InputEvent, _, cx| {
                if matches!(event, InputEvent::Change) {
                    this.update_note(id, None, Some(input.read(cx).value().to_string()), cx);
                }
            }),
        ];
        self.note = Some(NoteInputs { id, title, body, preview: false, _subscriptions: subscriptions });
        cx.notify();
    }

    fn update_note(&mut self, id: u64, title: Option<String>, body: Option<String>, cx: &mut Context<Self>) {
        let changed = self.store.note(id).is_some_and(|note| title.as_ref().is_some_and(|title| *title != note.title) || body.as_ref().is_some_and(|body| *body != note.body));
        if !changed {
            return;
        }
        if let Some(note) = self.store.note_mut(id) {
            if let Some(title) = title {
                note.title = title;
            }
            if let Some(body) = body {
                note.body = body;
            }
        }
        // Typing writes the file once after a short pause instead of on every key.
        self.note_save = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(std::time::Duration::from_millis(400)).await;
            let _ = this.update(cx, |this, _| {
                this.note_save = None;
                this.persist();
            });
        }));
        cx.notify();
    }

    /// Writes a pending note edit now (before another note opens or the note goes away).
    fn flush_note_save(&mut self) {
        if self.note_save.take().is_some() {
            self.persist();
        }
    }

    fn toggle_pin(&mut self, id: u64, cx: &mut Context<Self>) {
        self.note_save = None;
        if let Some(note) = self.store.note_mut(id) {
            note.pinned = !note.pinned;
        }
        self.persist();
        cx.notify();
    }

    fn delete_note(&mut self, id: u64, cx: &mut Context<Self>) {
        self.note_save = None;
        self.store.remove_note(id);
        if self.note.as_ref().is_some_and(|note| note.id == id) {
            self.note = None;
        }
        self.persist();
        cx.notify();
    }

    fn toggle_note_preview(&mut self, cx: &mut Context<Self>) {
        if let Some(note) = self.note.as_mut() {
            note.preview = !note.preview;
        }
        cx.notify();
    }

    fn render_note_list(&self, full_width: bool, cx: &mut Context<Self>) -> AnyElement {
        let palette = ::theme::palette(cx);
        let selected_id = self.note.as_ref().map(|note| note.id);
        let notes: Vec<(u64, String, bool, u64)> = self.store.ordered_notes(&self.filter.query).into_iter().map(|note| (note.id, note.title.clone(), note.pinned, note.updated)).collect();
        let rows = notes.into_iter().map(|(id, title, pinned, updated)| {
            let shown_title = if title.trim().is_empty() { "Untitled".to_string() } else { title };
            list_row(("todo-note-row", id as usize), selected_id == Some(id), cx)
                .on_click(cx.listener(move |this, _, window, cx| this.open_note(id, window, cx)))
                .children(pinned.then(|| ui::mirai_icon("pin").text_color(palette.text_muted)))
                .child(div().flex_1().min_w_0().truncate().child(shown_title))
                .child(meta_text(relative_time(now_seconds().saturating_sub(updated)), cx))
        });
        let empty = self.store.notes.is_empty();
        let list = v_flex().w_full().px(px(6.)).py(px(4.)).children(rows);
        v_flex()
            .flex_none()
            .when(full_width, |column| column.w_full())
            .when(!full_width, |column| column.w(LIST_WIDTH).border_r_1().border_color(palette.line))
            .h_full()
            .child(div().id("todo-note-list").flex_1().min_h_0().overflow_y_scrollbar().child(list).when(empty, |scroll| scroll.child(state_note("file-text", "No notes yet", None, cx))))
            .into_any_element()
    }

    fn render_note_editor(&self, narrow: bool, cx: &mut Context<Self>) -> AnyElement {
        let Some(note_inputs) = self.note.as_ref() else {
            let create = Button::new("todo-note-create").outline().h(CONTROL_HEIGHT).label("New note").on_click(cx.listener(|this, _, window, cx| this.new_note(window, cx)));
            return v_flex().flex_1().min_w_0().h_full().child(state_note("file-text", "No note open", Some(create.into_any_element()), cx)).into_any_element();
        };
        let Some(note) = self.store.note(note_inputs.id).cloned() else { return div().into_any_element() };
        let id = note.id;
        let editor = if note_inputs.preview {
            let text = if note.body.trim().is_empty() { "_Empty note_".to_string() } else { note.body.clone() };
            div().min_h(px(80.)).child(TextView::markdown(SharedString::from(format!("todo-note-{id}")), text).selectable(true).text_size(ui::synara::ui_size(cx))).into_any_element()
        } else {
            Textarea::new(&note_inputs.body).appearance(false).into_any_element()
        };
        let header = h_flex()
            .flex_none()
            .h(px(44.))
            .px_3()
            .gap_1()
            .items_center()
            .border_b_1()
            .border_color(::theme::palette(cx).line)
            .children(narrow.then(|| small_icon_button("todo-note-back", "chevron-left", cx).tooltip("Back to notes").on_click(cx.listener(|this, _, _, cx| {
                this.note = None;
                cx.notify();
            }))))
            .child(div().flex_1().min_w_0().child(Input::new(&note_inputs.title).appearance(false).text_size(tokens::TEXT_LG)))
            .child(Button::new("todo-note-preview").ghost().h(CONTROL_HEIGHT).label(if note_inputs.preview { "Edit" } else { "Preview" }).on_click(cx.listener(|this, _, _, cx| this.toggle_note_preview(cx))))
            .child(held_icon_button("todo-note-pin", "pin", note.pinned, cx).tooltip(if note.pinned { "Unpin" } else { "Pin" }).on_click(cx.listener(move |this, _, _, cx| this.toggle_pin(id, cx))))
            .child(small_icon_button("todo-note-delete", "trash", cx).tooltip("Delete note").on_click(cx.listener(move |this, _, _, cx| this.delete_note(id, cx))));
        let body = ui::motion::page_enter(div().p_4().child(editor), SharedString::from(format!("todo-note-enter-{id}")));
        v_flex().flex_1().min_w_0().h_full().child(header).child(div().id("todo-note-body").flex_1().min_h_0().overflow_y_scrollbar().child(body)).into_any_element()
    }

    pub(crate) fn render_notes(&mut self, _compact: bool, narrow: bool, _window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        if narrow {
            let content = if self.note.is_some() { self.render_note_editor(true, cx) } else { self.render_note_list(true, cx) };
            return div().size_full().child(content).into_any_element();
        }
        h_flex().size_full().child(self.render_note_list(false, cx)).child(self.render_note_editor(false, cx)).into_any_element()
    }
}
