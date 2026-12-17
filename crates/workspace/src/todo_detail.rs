//! The Todo page's detail panel: editable title and markdown description, status, priority, labels, due date,
//! and "Send to agent". Edits save as you type.

use gpui_kit::component::scroll::ScrollableElement as _;
use agent::thread::ThreadState;
use agent::todos::{date_in_days, is_valid_date};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{Input, InputEvent, InputState, Textarea, TextareaState};
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenuItem};
use gpui_kit::component::text::TextView;
use gpui_kit::component::{ActiveTheme as _, Disableable as _, Sizable as _, h_flex, v_flex};
use gpui_kit::*;
use ui::kit::tokens;

use crate::todo_view::{TodoView, due_color, due_label, priority_glyph, priority_items, status_glyph, status_items};

/// The header buttons show their words only when the detail panel is at least this wide; below it they are icons with tooltips.
const LABELS_FROM_WIDTH: f32 = 600.;

pub(crate) struct DetailInputs {
    pub(crate) id: u64,
    title: Entity<InputState>,
    description: Entity<TextareaState>,
    label: Entity<InputState>,
    due: Entity<InputState>,
    preview: bool,
    _subscriptions: Vec<Subscription>,
}

impl DetailInputs {
    pub(crate) fn focus_handles(&self, cx: &App) -> Vec<FocusHandle> {
        vec![self.title.read(cx).focus_handle(cx), self.description.read(cx).focus_handle(cx), self.label.read(cx).focus_handle(cx), self.due.read(cx).focus_handle(cx)]
    }
}

impl TodoView {
    pub(crate) fn open_detail(&mut self, id: u64, window: &mut Window, cx: &mut Context<Self>) {
        let Some(todo) = self.store.get(id).cloned() else { return };
        self.cursor = Some(id);
        window.focus(&self.focus, cx);
        if self.detail.as_ref().is_some_and(|detail| detail.id == id) {
            cx.notify();
            return;
        }
        let title = cx.new(|cx| InputState::new(window, cx).placeholder("Title").default_value(todo.title.clone()));
        let description = cx.new(|cx| TextareaState::new(window, cx).auto_grow(6, 30).placeholder("Add a description (markdown)").default_value(todo.description.clone()));
        let label = cx.new(|cx| InputState::new(window, cx).placeholder("Add label"));
        let due = cx.new(|cx| InputState::new(window, cx).placeholder("YYYY-MM-DD").default_value(todo.due.clone().unwrap_or_default()));
        let subscriptions = vec![
            cx.subscribe_in(&title, window, move |this, input, event: &InputEvent, _, cx| {
                if matches!(event, InputEvent::Change) {
                    this.update_title(id, input.read(cx).value().to_string(), cx);
                }
            }),
            cx.subscribe_in(&description, window, move |this, input, event: &InputEvent, _, cx| {
                if matches!(event, InputEvent::Change) {
                    this.update_description(id, input.read(cx).value().to_string(), cx);
                }
            }),
            cx.subscribe_in(&label, window, move |this, input, event: &InputEvent, window, cx| {
                if matches!(event, InputEvent::PressEnter { .. }) {
                    let name = input.read(cx).value().trim().to_string();
                    this.add_label(id, name, cx);
                    input.update(cx, |input, cx| input.set_value("", window, cx));
                }
            }),
            cx.subscribe_in(&due, window, move |this, input, event: &InputEvent, window, cx| {
                if matches!(event, InputEvent::PressEnter { .. }) {
                    let text = input.read(cx).value().trim().to_string();
                    if text.is_empty() || is_valid_date(&text) {
                        this.set_due(id, (!text.is_empty()).then_some(text), window, cx);
                    }
                }
            }),
        ];
        self.detail = Some(DetailInputs { id, title, description, label, due, preview: false, _subscriptions: subscriptions });
        cx.notify();
    }

    fn update_title(&mut self, id: u64, title: String, cx: &mut Context<Self>) {
        if self.store.get(id).is_some_and(|todo| todo.title != title) {
            if let Some(todo) = self.store.get_mut(id) {
                todo.title = title;
            }
            self.persist();
            cx.notify();
        }
    }

    fn update_description(&mut self, id: u64, description: String, cx: &mut Context<Self>) {
        if self.store.get(id).is_some_and(|todo| todo.description != description) {
            if let Some(todo) = self.store.get_mut(id) {
                todo.description = description;
            }
            self.persist();
            cx.notify();
        }
    }

    fn add_label(&mut self, id: u64, name: String, cx: &mut Context<Self>) {
        if name.is_empty() {
            return;
        }
        if let Some(todo) = self.store.get_mut(id) {
            if !todo.labels.iter().any(|label| label.eq_ignore_ascii_case(&name)) {
                todo.labels.push(name);
            }
        }
        self.persist();
        cx.notify();
    }

    fn remove_label(&mut self, id: u64, name: &str, cx: &mut Context<Self>) {
        if let Some(todo) = self.store.get_mut(id) {
            todo.labels.retain(|label| label != name);
        }
        self.persist();
        cx.notify();
    }

    fn set_due(&mut self, id: u64, due: Option<String>, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(todo) = self.store.get_mut(id) {
            todo.due = due.clone();
        }
        if let Some(detail) = self.detail.as_ref().filter(|detail| detail.id == id) {
            detail.due.update(cx, |input, cx| input.set_value(due.unwrap_or_default(), window, cx));
        }
        self.persist();
        cx.notify();
    }

    fn toggle_preview(&mut self, cx: &mut Context<Self>) {
        if let Some(detail) = self.detail.as_mut() {
            detail.preview = !detail.preview;
        }
        cx.notify();
    }

    fn close_detail(&mut self, cx: &mut Context<Self>) {
        self.detail = None;
        cx.notify();
    }

    fn render_detail_header(&self, id: u64, display_id: String, narrow: bool, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let send = Button::new("todo-send-agent").outline().small().icon(ui::mirai_icon("send").size(tokens::ICON_14)).tooltip("Send to agent: start a thread with this issue").on_click(cx.listener(move |this, _, _, cx| this.send_to_agent(id, cx)));
        let panel_width = if narrow { crate::todo_view::root_width() } else { crate::todo_view::detail_width() };
        let icon_only = panel_width < LABELS_FROM_WIDTH;
        let send = if icon_only { send } else { send.label("Send to agent") };
        let race_open = self.race_todo_ids.contains(&id);
        let race_blocker = crate::race_setup::blocker_text(&self.folder).filter(|_| !race_open);
        let race_tooltip = if race_open { "Race results for this todo" } else { race_blocker.unwrap_or("Race: run this on 2-3 agents in separate git worktrees, then pick the best") };
        let race = Button::new("todo-race").outline().small().disabled(race_blocker.is_some()).icon(ui::mirai_icon("worktree").size(tokens::ICON_14)).tooltip(race_tooltip).on_click(cx.listener(move |this, _, _, cx| if race_open { this.open_race(id, cx) } else { this.race_todo(id, cx) }));
        let race = if icon_only { race } else { race.label(if race_open { "Race results" } else { "Race" }) };
        h_flex()
            .flex_none()
            .h(px(44.))
            .px_3()
            .gap_2()
            .items_center()
            .border_b_1()
            .border_color(ui::synara::inset_border(cx))
            .child(Button::new("todo-detail-close").ghost().with_size(ui::ICON_BUTTON).icon(ui::mirai_icon(if narrow { "chevron-left" } else { "close" }).size(tokens::ICON_16)).tooltip(if narrow { "Back to the list" } else { "Close" }).on_click(cx.listener(|this, _, _, cx| this.close_detail(cx))))
            .child(div().text_size(tokens::text_ui_sm(cx)).text_color(cx.theme().muted_foreground).child(display_id))
            .child(div().flex_1())
            .child(h_flex().flex_none().gap_1().child(race).child(send).child(self.render_agent_choice(cx)))
            .child(Button::new("todo-detail-delete").ghost().with_size(ui::ICON_BUTTON).icon(ui::mirai_icon("trash").size(tokens::ICON_16)).tooltip("Delete").on_click(cx.listener(move |this, _, _, cx| this.delete_todo(id, cx))))
    }

    fn render_detail_properties(&self, id: u64, cx: &mut Context<Self>) -> Option<AnyElement> {
        let todo = self.store.get(id)?.clone();
        let detail = self.detail.as_ref()?;
        let view = cx.entity();
        let status_button = {
            let view = view.clone();
            let current = todo.status;
            Button::new("todo-detail-status").outline().icon(status_glyph(todo.status, cx)).label(todo.status.label()).dropdown_menu(move |menu, _, _| status_items(menu, &view, id, current))
        };
        let priority_button = {
            let view = view.clone();
            let current = todo.priority;
            Button::new("todo-detail-priority").outline().icon(priority_glyph(todo.priority, cx)).label(todo.priority.label()).dropdown_menu(move |menu, _, _| priority_items(menu, &view, id, current))
        };
        let due_text = todo.due.as_deref().map(due_label).unwrap_or_else(|| "Due date".to_string());
        let due_button = {
            let view = view.clone();
            let due_icon = ui::mirai_icon("clock").size(tokens::ICON_14).text_color(todo.due.as_deref().map(|due| due_color(due, cx)).unwrap_or(cx.theme().muted_foreground));
            Button::new("todo-detail-due").outline().icon(due_icon).label(due_text).dropdown_menu(move |menu, _, _| {
                let preset = |label: &'static str, days: Option<i64>, view: Entity<TodoView>| {
                    PopupMenuItem::new(label).on_click(move |_, window, cx| view.update(cx, |this, cx| this.set_due(id, days.map(date_in_days), window, cx)))
                };
                menu.min_w(px(160.)).item(preset("Today", Some(0), view.clone())).item(preset("Tomorrow", Some(1), view.clone())).item(preset("In a week", Some(7), view.clone())).separator().item(preset("No due date", None, view.clone()))
            })
        };
        let label_chips = todo.labels.iter().enumerate().map(|(index, name)| {
            let name_for_remove = name.clone();
            h_flex()
                .id(("todo-detail-label", index))
                .flex_none()
                .gap_1()
                .px_1p5()
                .h(px(22.))
                .items_center()
                .rounded(tokens::radius_sm())
                .border_1()
                .border_color(tokens::border(cx))
                .text_size(tokens::text_ui_sm(cx))
                .cursor_pointer()
                .hover(|style| style.opacity(0.7))
                .tooltip(|window, cx| gpui_kit::component::tooltip::Tooltip::new("Remove label").build(window, cx))
                .on_click(cx.listener(move |this, _, _, cx| this.remove_label(id, &name_for_remove, cx)))
                .child(name.clone())
                .child(ui::mirai_icon("close").size(tokens::ICON_12).text_color(cx.theme().muted_foreground))
        });
        Some(
            v_flex()
                .gap_2()
                .child(h_flex().gap_2().flex_wrap().child(status_button).child(priority_button).child(due_button))
                .child(h_flex().gap_2().flex_wrap().items_center().children(label_chips).child(div().w(px(130.)).child(Input::new(&detail.label))))
                .child(h_flex().gap_2().items_center().child(div().text_size(tokens::text_ui_sm(cx)).text_color(cx.theme().muted_foreground).child("Custom due date")).child(div().w(px(130.)).child(Input::new(&detail.due))))
                .into_any_element(),
        )
    }

    fn render_thread_line(&self, id: u64, cx: &mut Context<Self>) -> Option<AnyElement> {
        let todo = self.store.get(id)?;
        todo.thread_id.as_ref()?;
        let state = self.thread_state(todo);
        let text = match state {
            Some(ThreadState::Running) => "An agent is working on this",
            Some(ThreadState::Idle) => "An agent worked on this and is idle",
            Some(ThreadState::Failed) => "The agent stopped with an error",
            None => "The thread was deleted",
        };
        let open = state.is_some().then(|| Button::new("todo-open-thread").outline().icon(ui::mirai_icon("external-link").size(tokens::ICON_14)).label("Open thread").on_click(cx.listener(move |this, _, _, cx| this.open_thread(id, cx))));
        Some(h_flex().gap_2().items_center().child(div().flex_1().min_w_0().truncate().text_size(tokens::text_ui_sm(cx)).text_color(cx.theme().muted_foreground).child(text)).children(open).into_any_element())
    }

    pub(crate) fn render_detail(&mut self, narrow: bool, cx: &mut Context<Self>) -> AnyElement {
        let Some(detail) = self.detail.as_ref() else { return div().into_any_element() };
        let Some(todo) = self.store.get(detail.id).cloned() else { return div().into_any_element() };
        let id = todo.id;
        let display_id = self.store.display_id(&todo);
        let preview = detail.preview;
        let editor = if preview {
            let text = if todo.description.trim().is_empty() { "_No description_".to_string() } else { todo.description.clone() };
            div().min_h(px(80.)).child(TextView::markdown(SharedString::from(format!("todo-description-{id}")), text).selectable(true).text_size(ui::synara::ui_size(cx))).into_any_element()
        } else {
            Textarea::new(&detail.description).appearance(false).into_any_element()
        };
        let toggle = Button::new("todo-preview").ghost().label(if preview { "Edit" } else { "Preview" }).on_click(cx.listener(|this, _, _, cx| this.toggle_preview(cx)));
        let body = v_flex()
            .gap_4()
            .p_4()
            .child(Input::new(&detail.title).appearance(false).text_size(tokens::TEXT_LG))
            .children(self.render_detail_properties(id, cx))
            .children(self.render_thread_line(id, cx))
            .child(
                v_flex()
                    .gap_1()
                    .child(h_flex().items_center().child(div().flex_1().text_size(tokens::text_ui_sm(cx)).text_color(cx.theme().muted_foreground).child("Description")).child(toggle))
                    .child(editor),
            );
        v_flex()
            .id("todo-detail")
            .size_full()
            .min_w_0()
            .bg(cx.theme().background)
            .child(self.render_detail_header(id, display_id, narrow, cx))
            .child(div().id("todo-detail-body").flex_1().min_h_0().overflow_y_scrollbar().child(body))
            .into_any_element()
    }
}
