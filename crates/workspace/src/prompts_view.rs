//! Right drawer that manages saved prompts: a Project and a Global group, each prompt with edit,
//! delete (with confirm) and move up/down, and a "New prompt" button per group.

use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{Input, InputState, Textarea, TextareaState};
use gpui_kit::component::{ActiveTheme as _, Disableable as _, Sizable as _, h_flex, v_flex};
use gpui_kit::*;

use crate::MiraiWindow;
use crate::drawer::Drawer;
use crate::settings_kit::CONTROL_HEIGHT;
use crate::saved_prompts::{PresetOptions, PromptScope, SavedPrompt, delete_prompt, global_file, load_prompts, move_prompt, project_file, upsert_prompt};

struct EditForm {
    scope: PromptScope,
    id: Option<String>,
    title: Entity<InputState>,
    text: Entity<TextareaState>,
    model: Entity<InputState>,
    mode: Entity<InputState>,
    effort: Entity<InputState>,
}

fn optional_text(value: &str) -> Option<String> {
    let trimmed = value.trim();
    (!trimmed.is_empty()).then(|| trimmed.to_string())
}

struct PromptsView {
    project_root: String,
    project_prompts: Vec<SavedPrompt>,
    global_prompts: Vec<SavedPrompt>,
    editing: Option<EditForm>,
    confirm_delete: Option<(PromptScope, String)>,
}

impl MiraiWindow {
    pub(crate) fn open_prompts_drawer(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let project_root = self.project_root.clone();
        let view = cx.new(|_| PromptsView { project_root, project_prompts: Vec::new(), global_prompts: Vec::new(), editing: None, confirm_delete: None });
        view.update(cx, |view, _| view.reload());
        let subtitle = "Saved prompts and presets for the + menu".to_string();
        let drawer = Drawer::new("Prompts".to_string(), subtitle, view.into(), cx);
        self.open_drawer(drawer, window, cx);
    }
}

fn first_line(text: &str) -> String {
    text.trim().lines().next().unwrap_or_default().to_string()
}

impl PromptsView {
    fn reload(&mut self) {
        self.project_prompts = if self.project_root.is_empty() { Vec::new() } else { load_prompts(&project_file(&self.project_root)) };
        self.global_prompts = load_prompts(&global_file());
    }

    fn start_edit(&mut self, scope: PromptScope, prompt: Option<&SavedPrompt>, window: &mut Window, cx: &mut Context<Self>) {
        let title = prompt.map(|prompt| prompt.title.clone()).unwrap_or_default();
        let text = prompt.map(|prompt| prompt.text.clone()).unwrap_or_default();
        let title = cx.new(|cx| InputState::new(window, cx).placeholder("Title").default_value(title));
        let text = cx.new(|cx| TextareaState::new(window, cx).rows(8).placeholder("Prompt text").default_value(text));
        let options = prompt.map(|prompt| prompt.options.clone()).unwrap_or_default();
        let model = cx.new(|cx| InputState::new(window, cx).placeholder("Model (optional)").default_value(options.model.unwrap_or_default()));
        let mode = cx.new(|cx| InputState::new(window, cx).placeholder("Mode (optional)").default_value(options.mode.unwrap_or_default()));
        let effort = cx.new(|cx| InputState::new(window, cx).placeholder("Effort (optional)").default_value(options.effort.unwrap_or_default()));
        self.editing = Some(EditForm { scope, id: prompt.map(|prompt| prompt.id.clone()), title, text, model, mode, effort });
        self.confirm_delete = None;
        cx.notify();
    }

    fn save_edit(&mut self, cx: &mut Context<Self>) {
        let Some(form) = self.editing.take() else { return };
        let title = form.title.read(cx).value().to_string();
        let text = form.text.read(cx).value().to_string();
        let value_of = |input: &Entity<InputState>| optional_text(&input.read(cx).value());
        let options = PresetOptions { model: value_of(&form.model), mode: value_of(&form.mode), effort: value_of(&form.effort) };
        upsert_prompt(form.scope, &self.project_root, form.id.as_deref(), &title, &text, options);
        self.reload();
        cx.notify();
    }

    fn cancel_edit(&mut self, cx: &mut Context<Self>) {
        self.editing = None;
        cx.notify();
    }

    fn move_item(&mut self, scope: PromptScope, id: &str, direction: isize, cx: &mut Context<Self>) {
        move_prompt(scope, &self.project_root, id, direction);
        self.reload();
        cx.notify();
    }

    fn delete_confirmed(&mut self, cx: &mut Context<Self>) {
        if let Some((scope, id)) = self.confirm_delete.take() {
            delete_prompt(scope, &self.project_root, &id);
            self.reload();
        }
        cx.notify();
    }

    fn render_edit_form(&self, form: &EditForm, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme();
        v_flex()
            .gap_2()
            .p_3()
            .rounded(ui::kit::tokens::radius_xl())
            .bg(::theme::palette(cx).raised)
            .child(Input::new(&form.title).h(CONTROL_HEIGHT))
            .child(Textarea::new(&form.text))
            .child(div().text_xs().text_color(theme.muted_foreground).child("Placeholders: {file} {selection} {error} {branch}. Model, mode and effort apply when picked from Presets."))
            .child(h_flex().gap_2().child(div().flex_1().min_w_0().child(Input::new(&form.model).h(CONTROL_HEIGHT))).child(div().flex_1().min_w_0().child(Input::new(&form.mode).h(CONTROL_HEIGHT))).child(div().flex_1().min_w_0().child(Input::new(&form.effort).h(CONTROL_HEIGHT))))
            .child(
                h_flex()
                    .gap_2()
                    .justify_end()
                    .child(Button::new("prompt-cancel").label("Cancel").ghost().h(CONTROL_HEIGHT).on_click(cx.listener(|this, _, _, cx| this.cancel_edit(cx))))
                    .child(Button::new("prompt-save").label("Save").primary().h(CONTROL_HEIGHT).on_click(cx.listener(|this, _, _, cx| this.save_edit(cx)))),
            )
    }

    fn render_row(&self, scope: PromptScope, index: usize, prompt: &SavedPrompt, cx: &mut Context<Self>) -> AnyElement {
        if let Some(form) = self.editing.as_ref().filter(|form| form.scope == scope && form.id.as_deref() == Some(prompt.id.as_str())) {
            return self.render_edit_form(form, cx).into_any_element();
        }
        let theme = cx.theme();
        let row_key = (scope == PromptScope::Global) as usize * 1000 + index;
        let confirming = self.confirm_delete.as_ref().is_some_and(|(confirm_scope, id)| *confirm_scope == scope && *id == prompt.id);
        let actions = if confirming {
            h_flex()
                .gap_1()
                .flex_none()
                .child(Button::new(("prompt-delete-yes", row_key)).label("Delete prompt").danger().h(CONTROL_HEIGHT).on_click(cx.listener(|this, _, _, cx| this.delete_confirmed(cx))))
                .child(Button::new(("prompt-delete-no", row_key)).label("Keep").ghost().h(CONTROL_HEIGHT).on_click(cx.listener(|this, _, _, cx| {
                    this.confirm_delete = None;
                    cx.notify();
                })))
        } else {
            let (up_id, down_id, edit_prompt, delete_id) = (prompt.id.clone(), prompt.id.clone(), prompt.clone(), prompt.id.clone());
            h_flex()
                .gap_0p5()
                .flex_none()
                .child(Button::new(("prompt-up", row_key)).ghost().with_size(ui::ICON_BUTTON).icon(ui::mirai_icon("chevron-up")).tooltip("Move up").on_click(cx.listener(move |this, _, _, cx| this.move_item(scope, &up_id, -1, cx))))
                .child(Button::new(("prompt-down", row_key)).ghost().with_size(ui::ICON_BUTTON).icon(ui::mirai_icon("chevron-down")).tooltip("Move down").on_click(cx.listener(move |this, _, _, cx| this.move_item(scope, &down_id, 1, cx))))
                .child(Button::new(("prompt-edit", row_key)).ghost().with_size(ui::ICON_BUTTON).icon(ui::mirai_icon("pencil")).tooltip("Edit").on_click(cx.listener(move |this, _, window, cx| this.start_edit(scope, Some(&edit_prompt), window, cx))))
                .child(Button::new(("prompt-delete", row_key)).ghost().with_size(ui::ICON_BUTTON).icon(ui::mirai_icon("trash")).tooltip("Delete").on_click(cx.listener(move |this, _, _, cx| {
                    this.confirm_delete = Some((scope, delete_id.clone()));
                    cx.notify();
                })))
        };
        h_flex()
            .gap_2()
            .px_3()
            .py_2()
            .items_center()
            .rounded(ui::kit::tokens::radius_lg())
            .bg(::theme::palette(cx).raised)
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .child(div().truncate().text_sm().font_weight(FontWeight::MEDIUM).child(prompt.title.clone()))
                    .child(div().truncate().text_xs().text_color(theme.muted_foreground).child(first_line(&prompt.text))),
            )
            .child(actions)
            .into_any_element()
    }

    fn render_group(&self, scope: PromptScope, heading: &'static str, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let muted = cx.theme().muted_foreground;
        let prompts = if scope == PromptScope::Project { &self.project_prompts } else { &self.global_prompts };
        let no_project = scope == PromptScope::Project && self.project_root.is_empty();
        let adding_here = self.editing.as_ref().filter(|form| form.scope == scope && form.id.is_none());
        let button_id = if scope == PromptScope::Project { "prompt-new-project" } else { "prompt-new-global" };
        let mut group = v_flex().gap_2().child(
            h_flex()
                .items_center()
                .child(div().flex_1().text_sm().font_weight(FontWeight::SEMIBOLD).child(heading))
                .child(Button::new(button_id).ghost().with_size(ui::ICON_BUTTON).icon(ui::mirai_icon("plus")).label("New prompt").disabled(no_project).on_click(cx.listener(move |this, _, window, cx| this.start_edit(scope, None, window, cx)))),
        );
        if no_project {
            return group.child(div().text_xs().text_color(muted).child("Open a project to keep prompts for it."));
        }
        if prompts.is_empty() && adding_here.is_none() {
            group = group.child(div().text_xs().text_color(muted).child("No prompts yet."));
        }
        for (index, prompt) in prompts.iter().enumerate() {
            group = group.child(self.render_row(scope, index, prompt, cx));
        }
        if let Some(form) = adding_here {
            group = group.child(self.render_edit_form(form, cx));
        }
        group
    }
}

impl Render for PromptsView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div().id("prompts-body").size_full().overflow_y_scrollbar().child(v_flex().gap_5().p_4().child(self.render_group(PromptScope::Project, "Project", cx)).child(self.render_group(PromptScope::Global, "Global", cx)))
    }
}
