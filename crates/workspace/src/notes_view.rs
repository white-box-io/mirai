//! The Todo page's Notes tab: a list (pinned first) on the left, a markdown editor on the right.
//! Edits save as you type.

use gpui_kit::component::scroll::ScrollableElement as _;
use agent::todos::now_seconds;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{Input, InputEvent, InputState, Textarea, TextareaState};
use gpui_kit::component::text::TextView;
use gpui_kit::component::{ActiveTheme as _, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use ui::kit::settings::settings_empty_state;
use ui::kit::tokens;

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
        self.persist();
        cx.notify();
    }

    fn toggle_pin(&mut self, id: u64, cx: &mut Context<Self>) {
        if let Some(note) = self.store.note_mut(id) {
            note.pinned = !note.pinned;
        }
        self.persist();
        cx.notify();
    }

    fn delete_note(&mut self, id: u64, cx: &mut Context<Self>) {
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
        let theme = cx.theme().clone();
        let selected_id = self.note.as_ref().map(|note| note.id);
        let notes: Vec<(u64, String, bool, u64)> = self.store.ordered_notes(&self.filter.query).into_iter().map(|note| (note.id, note.title.clone(), note.pinned, note.updated)).collect();
        let rows = notes.into_iter().map(|(id, title, pinned, updated)| {
            let shown_title = if title.trim().is_empty() { "Untitled".to_string() } else { title };
            let hover_fill = tokens::row_hover(cx);
            h_flex()
                .id(("todo-note-row", id as usize))
                .h(px(34.))
                .px_3()
                .gap_2()
                .items_center()
                .cursor_pointer()
                .when(selected_id == Some(id), |row| row.bg(tokens::sidebar_selected(cx)))
                .hover(move |style| style.bg(hover_fill))
                .on_click(cx.listener(move |this, _, window, cx| this.open_note(id, window, cx)))
                .children(pinned.then(|| ui::mirai_icon("pin").size(tokens::ICON_12).text_color(theme.primary)))
                .child(div().flex_1().min_w_0().truncate().text_size(tokens::text_ui(cx)).child(shown_title))
                .child(div().flex_none().text_size(tokens::text_ui_sm(cx)).text_color(theme.muted_foreground.opacity(0.8)).child(relative_time(now_seconds().saturating_sub(updated))))
        });
        let empty = self.store.notes.is_empty();
        let list = v_flex().w_full().children(rows);
        v_flex()
            .flex_none()
            .when(full_width, |column| column.w_full())
            .when(!full_width, |column| column.w(LIST_WIDTH).border_r_1().border_color(ui::synara::inset_border(cx)))
            .h_full()
            .child(div().id("todo-note-list").flex_1().min_h_0().overflow_y_scrollbar().child(list).when(empty, |scroll| scroll.child(div().py_8().child(settings_empty_state("No notes yet", "Press C or New to write one.", cx)))))
            .into_any_element()
    }

    fn render_note_editor(&self, narrow: bool, cx: &mut Context<Self>) -> AnyElement {
        let Some(note_inputs) = self.note.as_ref() else {
            return div().flex_1().min_w_0().child(div().py_10().child(settings_empty_state("No note open", "Pick a note on the left, or create a new one.", cx))).into_any_element();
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
            .border_color(ui::synara::inset_border(cx))
            .children(narrow.then(|| Button::new("todo-note-back").ghost().with_size(ui::ICON_BUTTON).icon(ui::mirai_icon("chevron-left").size(tokens::ICON_16)).tooltip("Back to notes").on_click(cx.listener(|this, _, _, cx| {
                this.note = None;
                cx.notify();
            }))))
            .child(div().flex_1().min_w_0().child(Input::new(&note_inputs.title).appearance(false).text_size(tokens::TEXT_LG)))
            .child(Button::new("todo-note-preview").ghost().label(if note_inputs.preview { "Edit" } else { "Preview" }).on_click(cx.listener(|this, _, _, cx| this.toggle_note_preview(cx))))
            .child(Button::new("todo-note-pin").ghost().with_size(ui::ICON_BUTTON).icon(ui::mirai_icon("pin").size(tokens::ICON_16).text_color(if note.pinned { cx.theme().primary } else { cx.theme().muted_foreground })).tooltip(if note.pinned { "Unpin" } else { "Pin" }).on_click(cx.listener(move |this, _, _, cx| this.toggle_pin(id, cx))))
            .child(Button::new("todo-note-delete").ghost().with_size(ui::ICON_BUTTON).icon(ui::mirai_icon("trash").size(tokens::ICON_16)).tooltip("Delete note").on_click(cx.listener(move |this, _, _, cx| this.delete_note(id, cx))));
        v_flex().flex_1().min_w_0().h_full().child(header).child(div().id("todo-note-body").flex_1().min_h_0().overflow_y_scrollbar().child(div().p_4().child(editor))).into_any_element()
    }

    pub(crate) fn render_notes(&mut self, _compact: bool, narrow: bool, _window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        if narrow {
            let content = if self.note.is_some() { self.render_note_editor(true, cx) } else { self.render_note_list(true, cx) };
            return div().size_full().child(content).into_any_element();
        }
        h_flex().size_full().child(self.render_note_list(false, cx)).child(self.render_note_editor(false, cx)).into_any_element()
    }
}
