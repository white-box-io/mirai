//! "Improve prompt": sends the draft plus project facts to a one-shot AI call and shows the sharper
//! task in the right drawer. Replace draft, Insert below, Cancel; after a replace, Undo restores the old draft.

use gpui_kit::component::scroll::ScrollableElement as _;
use std::os::windows::process::CommandExt as _;

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::theme::Theme;
use gpui_kit::component::{ActiveTheme as _, Disableable as _, Sizable as _, Size, h_flex, v_flex};
use gpui_kit::*;
use ui::kit::tokens;

use crate::MiraiWindow;
use crate::drawer::Drawer;
use crate::keymap::ImprovePrompt;

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const MAX_ANSWER_TOKENS: u32 = 1200;
const MAX_CONTEXT_CHARS: usize = 4000;
const NO_KEY_MESSAGE: &str = "Add an API key in Settings → API keys";

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct DraftContext {
    pub draft: String,
    pub project: String,
    pub file: String,
    pub selection: String,
    pub changed_files: Vec<String>,
}

fn cut(text: &str) -> String {
    text.chars().take(MAX_CONTEXT_CHARS).collect()
}

pub(crate) fn build_request(context: &DraftContext) -> String {
    let changed = if context.changed_files.is_empty() { "none".to_string() } else { context.changed_files.join(", ") };
    format!(
        "Rewrite the draft below into a precise task for a coding agent.\n\
         Answer with the task only, in plain text, with these sections: Goal, Files, Steps, Rules, How to check.\n\
         Keep the user's intent. Do not invent files that are not listed or implied. Keep it short.\n\n\
         Project: {}\nOpen file: {}\nChanged files: {}\nSelection:\n{}\n\nDraft:\n{}",
        context.project,
        context.file,
        changed,
        cut(&context.selection),
        cut(&context.draft)
    )
}

fn friendly_error(error: &str) -> String {
    if error.contains("no API key") { NO_KEY_MESSAGE.to_string() } else { error.to_string() }
}

fn changed_files(project_root: &str) -> Vec<String> {
    if project_root.is_empty() {
        return Vec::new();
    }
    let output = std::process::Command::new("git").args(["status", "--porcelain"]).current_dir(project_root).creation_flags(CREATE_NO_WINDOW).output();
    let Ok(output) = output else { return Vec::new() };
    String::from_utf8_lossy(&output.stdout).lines().filter_map(|line| line.get(3..)).map(|path| path.trim().to_string()).take(40).collect()
}

enum Stage {
    Working,
    Ready(String),
    Failed(String),
    Replaced,
}

struct ImproverView {
    mirai: Entity<MiraiWindow>,
    original: String,
    stage: Stage,
}

pub(crate) fn improve_button(has_text: bool, theme: &Theme) -> Button {
    Button::new("improve-prompt")
        .ghost()
        .with_size(Size::Size(tokens::CHIP_HEIGHT))
        .icon(ui::mirai_icon("sparkle").size(tokens::ICON).text_color(theme.muted_foreground))
        .rounded(px(3.))
        .border_1()
        .border_color(ui::synara::hairline(theme))
        .opacity(if has_text { 1. } else { 0.5 })
        .tooltip("Improve prompt (Ctrl+Shift+I)")
}

impl MiraiWindow {
    pub(crate) fn on_improve_prompt(&mut self, _: &ImprovePrompt, window: &mut Window, cx: &mut Context<Self>) {
        self.improve_prompt(window, cx);
    }

    pub(crate) fn improve_prompt(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let draft = self.composer.read(cx).value().to_string();
        if draft.trim().is_empty() {
            return;
        }
        let pane = self.editor_pane.read(cx);
        let project_name = std::path::Path::new(&self.project_root).file_name().map(|name| name.to_string_lossy().to_string()).unwrap_or_default();
        let context = DraftContext {
            draft: draft.clone(),
            project: project_name,
            file: pane.active_file_path().map(|path| path.display().to_string()).unwrap_or_default(),
            selection: pane.selection_snippet(cx).map(|(_, block)| block).unwrap_or_default(),
            changed_files: Vec::new(),
        };
        let project_root = self.project_root.clone();
        let fallback = self.one_shot_target();
        let mirai = cx.entity();
        let view = cx.new(|_| ImproverView { mirai, original: draft, stage: Stage::Working });
        let drawer = Drawer::new("Improve prompt".to_string(), "A sharper task from your draft".to_string(), view.clone().into(), cx);
        self.open_drawer(drawer, window, cx);
        view.update(cx, |view, cx| view.start(context, project_root, fallback, cx));
    }

    /// The thread's own account and folder, for the improver when no API key is saved.
    fn one_shot_target(&self) -> OneShotTarget {
        let hub = self.hub.read();
        let thread = self.selected_thread.as_deref().and_then(|thread_id| hub.thread(thread_id));
        let agent_index = thread.map(|thread| thread.agent_index).unwrap_or(hub.default_agent);
        let agent_id = (agent_index < hub.pool.agent_count()).then(|| hub.pool.agent(agent_index).spec.id.clone()).unwrap_or_default();
        let cwd = thread.map(|thread| thread.cwd.clone()).filter(|folder| !folder.is_empty()).unwrap_or_else(|| hub.working_folder.clone());
        OneShotTarget { hub: self.hub.clone(), agent_id, cwd }
    }
}

/// A hidden session on the thread's account, used when there is no API key.
struct OneShotTarget {
    hub: hub::HubHandle,
    agent_id: String,
    cwd: String,
}

async fn ask_through_account(target: OneShotTarget, request: String) -> Result<String, String> {
    if target.agent_id.is_empty() {
        return Err(NO_KEY_MESSAGE.to_string());
    }
    let answer = target.hub.call(hub::HubCall::OneShot { agent_id: target.agent_id, cwd: target.cwd, prompt: format!("{request}\n\nAnswer with the text only. Do not use tools.") }).await;
    match answer {
        Ok(value) => value.get("text").and_then(|text| text.as_str()).map(String::from).ok_or_else(|| NO_KEY_MESSAGE.to_string()),
        Err(_) => Err(NO_KEY_MESSAGE.to_string()),
    }
}

impl ImproverView {
    fn start(&mut self, mut context: DraftContext, project_root: String, fallback: OneShotTarget, cx: &mut Context<Self>) {
        let work = cx.background_spawn(async move {
            context.changed_files = changed_files(&project_root);
            let request = build_request(&context);
            let answer = agent::api_keys::ask(&request, MAX_ANSWER_TOKENS).map_err(|error| friendly_error(&error.to_string()));
            (request, answer)
        });
        cx.spawn(async move |view, cx| {
            let (request, answer) = work.await;
            let result = match answer {
                Err(message) if message == NO_KEY_MESSAGE => ask_through_account(fallback, request).await,
                other => other,
            };
            view.update(cx, |view, cx| {
                view.stage = match result {
                    Ok(text) => Stage::Ready(text),
                    Err(message) => Stage::Failed(message),
                };
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn replace_draft(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Stage::Ready(text) = &self.stage else { return };
        let text = text.clone();
        self.mirai.update(cx, |mirai, cx| mirai.set_composer_text(text, window, cx));
        self.stage = Stage::Replaced;
        cx.notify();
    }

    fn insert_below(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Stage::Ready(text) = &self.stage else { return };
        let text = text.clone();
        self.mirai.update(cx, |mirai, cx| {
            let current = mirai.composer.read(cx).value().to_string();
            mirai.set_composer_text(format!("{}\n\n{}", current.trim_end(), text), window, cx);
            mirai.close_drawer(cx);
        });
    }

    fn undo(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let original = self.original.clone();
        self.mirai.update(cx, |mirai, cx| {
            mirai.set_composer_text(original, window, cx);
            mirai.close_drawer(cx);
        });
    }

    fn cancel(&mut self, cx: &mut Context<Self>) {
        self.mirai.update(cx, |mirai, cx| mirai.close_drawer(cx));
    }

    fn render_actions(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let ready = matches!(self.stage, Stage::Ready(_));
        let replaced = matches!(self.stage, Stage::Replaced);
        h_flex()
            .gap_2()
            .child(Button::new("improve-replace").label("Replace draft").primary().disabled(!ready).on_click(cx.listener(|this, _, window, cx| this.replace_draft(window, cx))))
            .child(Button::new("improve-insert").label("Insert below").outline().disabled(!ready).on_click(cx.listener(|this, _, window, cx| this.insert_below(window, cx))))
            .child(Button::new("improve-undo").label("Undo").outline().disabled(!replaced).on_click(cx.listener(|this, _, window, cx| this.undo(window, cx))))
            .child(Button::new("improve-cancel").label("Cancel").ghost().on_click(cx.listener(|this, _, _, cx| this.cancel(cx))))
    }
}

impl Render for ImproverView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let (answer, muted) = match &self.stage {
            Stage::Working => ("Improving your prompt…".to_string(), true),
            Stage::Ready(text) => (text.clone(), false),
            Stage::Failed(message) => (message.clone(), true),
            Stage::Replaced => ("Draft replaced. Undo brings back your old draft.".to_string(), true),
        };
        let answer_color = if muted { theme.muted_foreground } else { theme.foreground };
        let actions = self.render_actions(cx);
        let scrolling_texts = v_flex()
            .id("improver-body")
            .flex_1()
            .min_h_0()
            .overflow_y_scrollbar()
            .gap_4()
            .p_4()
            .child(
                v_flex()
                    .flex_none()
                    .gap_1()
                    .child(div().text_xs().text_color(theme.muted_foreground).child("Your draft"))
                    .child(div().p_3().rounded(tokens::BUTTON_RADIUS).border_1().border_color(ui::synara::hairline(&theme)).text_sm().text_color(theme.muted_foreground).child(self.original.clone())),
            )
            .child(
                v_flex()
                    .flex_none()
                    .gap_1()
                    .child(div().text_xs().text_color(theme.muted_foreground).child("Improved"))
                    .child(div().p_3().rounded(tokens::BUTTON_RADIUS).border_1().border_color(ui::synara::hairline(&theme)).text_sm().text_color(answer_color).child(answer)),
            );
        v_flex().size_full().min_h_0().child(scrolling_texts).child(div().flex_none().p_4().pt_0().child(actions))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn request_contains_all_context() {
        let context = DraftContext { draft: "fix login".into(), project: "shop".into(), file: "a.php".into(), selection: "x()".into(), changed_files: vec!["a.php".into(), "b.php".into()] };
        let request = build_request(&context);
        for part in ["fix login", "shop", "a.php", "x()", "a.php, b.php", "How to check"] {
            assert!(request.contains(part), "missing {part}");
        }
    }

    #[::core::prelude::v1::test]
    fn no_changes_reads_none() {
        assert!(build_request(&DraftContext::default()).contains("Changed files: none"));
    }

    #[::core::prelude::v1::test]
    fn missing_key_error_is_friendly() {
        assert_eq!(friendly_error("no API key saved: add one in Settings"), NO_KEY_MESSAGE);
        assert_eq!(friendly_error("timeout"), "timeout");
    }
}
