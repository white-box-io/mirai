//! mmwm's composer: a rounded outer ring with the mono strip on top, the white field inside (text, then a row
//! of plus, model picker, access picker, mic and the glitter send button). The only rounded thing in mmwm.
//! Sending on Home starts a new thread in the picked project; on a thread it sends there.

mod pickers;
mod send_button;
mod strip;

use gpui_kit::component::ActiveTheme as _;
use gpui_kit::component::input::Textarea;
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::*;
use hub::HubCall;

use crate::MmwmWindow;
use crate::look;
use crate::window::nav::Page;

const OUTER_RADIUS: Pixels = px(18.);
const FIELD_RADIUS: Pixels = px(14.);

impl MmwmWindow {
    pub(crate) fn render_composer(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let has_text = !self.composer.read(cx).value().trim().is_empty();
        let plus = look::icon_button("mmwm-attach", "plus", 26., cx).rounded_full().on_click(cx.listener(|this, _, window, cx| this.attach_files(window, cx)));
        let mic = composer_input::composer_mic::mic_button(&self.composer, cx.theme());
        let send = send_button::send_button(has_text, cx).on_click(cx.listener(|this, _, window, cx| this.send_from_composer(window, cx)));
        let row = h_flex()
            .gap(px(4.))
            .items_center()
            .child(plus)
            .child(self.render_model_picker(cx))
            .child(div().flex_1())
            .child(self.render_access_picker(cx))
            .children(mic)
            .child(send);
        let field = v_flex()
            .bg(look::card_bg(cx))
            .rounded(FIELD_RADIUS)
            .border_1()
            .border_color(cx.theme().foreground.opacity(0.10))
            .shadow(vec![BoxShadow { color: black().opacity(0.05), offset: point(px(0.), px(1.)), blur_radius: px(3.), spread_radius: px(0.), inset: false }])
            .px(px(14.))
            .pt(px(12.))
            .pb(px(10.))
            .gap(px(14.))
            .child(div().text_size(px(14.)).child(Textarea::new(&self.composer).appearance(false)))
            .child(row);
        v_flex().w_full().p(px(4.)).gap(px(4.)).rounded(OUTER_RADIUS).bg(look::ring_fill(cx)).child(self.render_strip(cx)).child(field)
    }

    /// Takes the draft out of the box; None when it is empty.
    fn take_draft(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<String> {
        let text = self.composer.read(cx).value().trim().to_string();
        if text.is_empty() {
            return None;
        }
        self.composer.update(cx, |composer, cx| composer.set_value("", window, cx));
        Some(text)
    }

    pub(crate) fn send_from_composer(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(text) = self.take_draft(window, cx) else { return };
        agent::sounds::play(agent::sounds::Sound::Sent);
        let hub = self.hub.clone();
        let folder = self.current_folder();
        let existing = self.page().thread_id().map(String::from);
        let agent_id = self.home_agent.clone();
        cx.spawn_in(window, async move |this, cx| {
            let text = composer_input::mention_expand::expand_in_background(cx, text, folder.clone()).await;
            let thread_id = match existing {
                Some(thread_id) => thread_id,
                None => {
                    chat_transcript::empty_chat_backdrop::next_picture();
                    let Ok(answer) = hub.call(HubCall::NewThread { agent_id, cwd: Some(folder) }).await else { return };
                    let Some(thread_id) = answer.get("threadId").and_then(|id| id.as_str()).map(String::from) else {
                        let problem = answer.get("error").and_then(|error| error.as_str()).unwrap_or("could not open a thread").to_string();
                        hub.read().notice.replace(problem);
                        return;
                    };
                    let opened = thread_id.clone();
                    let _ = this.update_in(cx, |this, window, cx| this.open_thread(opened, window, cx));
                    thread_id
                }
            };
            if let Ok(answer) = hub.call(HubCall::SendMessage { thread_id, prompt: text }).await
                && let Some(problem) = answer.get("error").and_then(|error| error.as_str())
            {
                hub.read().notice.replace(problem.to_string());
            }
        })
        .detach();
    }

    /// Ctrl+Q / "Add to queue": the draft starts as a task of its own in `folder`, on the best free account,
    /// without leaving the page you are on.
    pub(crate) fn add_draft_to_queue(&mut self, folder: String, window: &mut Window, cx: &mut Context<Self>) {
        let Some(prompt) = self.take_draft(window, cx) else { return };
        agent::sounds::play(agent::sounds::Sound::Sent);
        self.quick_switch = None;
        self.hub.send(HubCall::StartTask { agent_id: "auto".into(), prompt, cwd: Some(folder), model: None, owns: Vec::new(), template: None, parent_thread_id: None });
        cx.notify();
    }

    /// The plus: pick files, and each goes into the draft as an `@path` mention.
    fn attach_files(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let paths = cx.prompt_for_paths(PathPromptOptions { files: true, directories: false, multiple: true, prompt: Some("Attach".into()) });
        cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(paths))) = paths.await else { return };
            let mentions: Vec<String> = paths.iter().map(|path| format!("@{}", path.to_string_lossy())).collect();
            let _ = this.update_in(cx, |this, window, cx| this.add_to_draft(&mentions.join(" "), window, cx));
        })
        .detach();
    }

    fn add_to_draft(&mut self, text: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.composer.update(cx, |composer, cx| {
            let draft = composer.value().to_string();
            let joined = if draft.trim().is_empty() { format!("{text} ") } else { format!("{} {text} ", draft.trim_end()) };
            composer.set_value(joined, window, cx);
        });
        self.focus_composer(window, cx);
    }

    /// Answer a question in the chat by typing: Home or the thread's composer gets the focus.
    pub(crate) fn type_answer(&mut self, thread_id: String, window: &mut Window, cx: &mut Context<Self>) {
        self.go_to(Page::Thread(thread_id), window, cx);
        self.focus_composer(window, cx);
    }
}
