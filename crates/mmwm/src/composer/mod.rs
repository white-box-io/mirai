//! mmwm's composer: a rounded outer ring with the mono strip on top, the white field inside (text, then a row
//! of plus, model picker, access picker, mic and the glitter send button). The only rounded thing in mmwm.
//! Sending on Home starts a new thread in the picked project; on a thread it sends there.

mod pickers;
mod send_button;
mod strip;
mod suggest;

pub(crate) use suggest::Suggest;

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

/// Makes a worktree beside the project (as the main window's New worktree does) and adds it as a project, so
/// both windows see it. Returns its folder.
async fn start_worktree(hub: &hub::HubHandle, project: &str, task: &str, cx: &mut AsyncWindowContext) -> Result<String, String> {
    let (project, task) = (std::path::PathBuf::from(project), task.to_string());
    let (folder, _) = cx.background_executor().spawn(async move { git_panel::thread_ship::new_worktree(&project, &task) }).await?;
    let folder = hub::windows_folder(&folder.to_string_lossy());
    let created = hub.call(HubCall::Project(hub::ProjectCall::Create { folder: folder.clone() })).await.map_err(|error| error.to_string())?;
    if let Some(problem) = created.get("error").and_then(|error| error.as_str()) {
        return Err(problem.to_string());
    }
    Ok(folder)
}

impl MmwmWindow {
    pub(crate) fn render_composer(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let has_text = !self.composer.read(cx).value().trim().is_empty();
        let running = self.shown_thread_running();
        let plus = look::icon_button("mmwm-attach", "plus", 26., cx).rounded_full().on_click(cx.listener(|this, _, window, cx| this.attach_files(window, cx)));
        let mic = composer_input::composer_mic::mic_button(&self.composer, cx.theme());
        let send = send_button::send_button(has_text, running, cx).on_click(cx.listener(move |this, _, window, cx| {
            // While the agent works, typed text joins the queue; an empty box means Stop.
            if running && !this.composer.read(cx).value().trim().is_empty() {
                this.send_from_composer(window, cx);
            } else if running {
                this.stop_shown_thread();
            } else {
                this.send_from_composer(window, cx);
            }
        }));
        let row = h_flex()
            .gap(px(4.))
            .items_center()
            .child(plus)
            .child(self.render_model_picker(cx))
            .child(div().flex_1())
            .children(self.render_place_picker(cx))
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
        let queued = self.render_queued(running, cx);
        let frame = v_flex()
            .w_full()
            .p(px(4.))
            .gap(px(4.))
            .rounded(OUTER_RADIUS)
            .bg(look::ring_fill(cx))
            .capture_action(cx.listener(Self::on_suggest_up))
            .capture_action(cx.listener(Self::on_suggest_down))
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                let key = event.keystroke.key.as_str();
                if this.on_suggest_key(key, window, cx) {
                    cx.stop_propagation();
                } else if key == "escape" && this.composer.read(cx).value().is_empty() && this.stop_shown_thread() {
                    cx.stop_propagation();
                }
            }))
            .child(self.render_strip(cx))
            .child(field);
        let suggestions = self.render_suggestions(cx);
        v_flex().w_full().gap(px(6.)).children(queued).children(suggestions).child(frame)
    }

    /// The shown thread runs a turn (or waits for its session to run one).
    pub(crate) fn shown_thread_running(&self) -> bool {
        let hub = self.hub.read();
        self.page().thread_id().and_then(|thread_id| hub.thread(thread_id)).is_some_and(|thread| thread.state == agent::thread::ThreadState::Running || thread.queued_prompt.is_some())
    }

    /// Stops the shown thread's turn; true when one was running.
    pub(crate) fn stop_shown_thread(&self) -> bool {
        let Some(thread_id) = self.page().thread_id().map(String::from) else { return false };
        if !self.shown_thread_running() {
            return false;
        }
        agent::sounds::play(agent::sounds::Sound::Cancelled);
        self.hub.send(HubCall::StopThread { thread_id });
        true
    }

    /// Messages typed while the agent works wait above the box, as in the main window: edit, remove, send now.
    fn render_queued(&self, running: bool, cx: &mut Context<Self>) -> Option<AnyElement> {
        let thread_id = self.page().thread_id()?.to_string();
        let follow_ups = self.hub.read().thread(&thread_id).map(|thread| thread.follow_ups.clone()).unwrap_or_default();
        let composer = self.composer.clone();
        let edit: composer_input::follow_ups::EditFollowUp = std::rc::Rc::new(move |text, window, cx| composer.update(cx, |composer, cx| composer.set_value(text, window, cx)));
        composer_input::follow_ups::render_follow_ups("mmwm", &thread_id, &follow_ups, running, &self.hub, edit, cx)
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
        let own_worktree = existing.is_none() && self.home_worktree;
        // A worktree is picked for one thread at a time, never left on.
        self.home_worktree = false;
        cx.spawn_in(window, async move |this, cx| {
            let text = composer_input::mention_expand::expand_in_background(cx, text, folder.clone()).await;
            let thread_id = match existing {
                Some(thread_id) => thread_id,
                None => {
                    let folder = if own_worktree {
                        match start_worktree(&hub, &folder, &text, cx).await {
                            Ok(worktree) => worktree,
                            Err(problem) => {
                                hub.read().notice.replace(format!("Worktree failed: {problem}"));
                                return;
                            }
                        }
                    } else {
                        folder
                    };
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
