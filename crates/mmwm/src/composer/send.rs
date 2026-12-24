//! Sending: a first message starts a thread (in a worktree of its own when picked), later ones go to the shown
//! thread. While it works, a message goes in at its next step, or after the turn. Text is never lost on a failure.

use gpui_kit::*;
use hub::HubCall;

use super::Draft;
use super::attachments::with_references;
use crate::MmwmWindow;
use crate::kit::{Sound, play};

/// The hub's own words when a call failed.
fn problem_in(answer: &serde_json::Value) -> Option<String> {
    answer.get("error").and_then(|error| error.as_str()).map(String::from)
}

/// Makes a worktree beside the project (as the main window's New worktree does) and adds it as a project, so
/// both windows see it. Returns its folder.
async fn start_worktree(hub: &hub::HubHandle, project: &str, task: &str, cx: &mut AsyncWindowContext) -> Result<String, String> {
    let (project, task) = (std::path::PathBuf::from(project), task.to_string());
    let (folder, _) = cx.background_executor().spawn(async move { git_panel::thread_ship::new_worktree(&project, &task) }).await?;
    let folder = hub::windows_folder(&folder.to_string_lossy());
    let created = hub.call(HubCall::Project(hub::ProjectCall::Create { folder: folder.clone() })).await.map_err(|error| error.to_string())?;
    problem_in(&created).map_or(Ok(folder), Err)
}

/// What a new thread starts with.
struct NewThread {
    folder: String,
    agent_id: Option<String>,
    own_worktree: bool,
}

/// Opens the thread and returns its id.
async fn start_thread(hub: &hub::HubHandle, wanted: NewThread, task: &str, cx: &mut AsyncWindowContext) -> Result<String, String> {
    let folder = match wanted.own_worktree {
        true => start_worktree(hub, &wanted.folder, task, cx).await.map_err(|problem| format!("Worktree failed: {problem}"))?,
        false => wanted.folder,
    };
    let answer = hub.call(HubCall::NewThread { agent_id: wanted.agent_id, cwd: Some(folder) }).await.map_err(|error| error.to_string())?;
    let thread_id = answer.get("threadId").and_then(|id| id.as_str()).map(String::from);
    thread_id.ok_or_else(|| problem_in(&answer).unwrap_or_else(|| "Could not open a thread".into()))
}

impl MmwmWindow {
    /// Stops the shown thread's turn; true when one was running.
    pub(crate) fn stop_shown_thread(&self) -> bool {
        let Some(thread_id) = self.page().thread_id().map(String::from).filter(|_| self.shown.composer.running) else { return false };
        play(Sound::Cancelled);
        self.hub.send(HubCall::StopThread { thread_id });
        true
    }

    /// Takes the draft out of the box; None when it is empty.
    fn take_draft(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<Draft> {
        if self.draft_is_empty(cx) {
            return None;
        }
        let draft = Draft { text: self.composer.read(cx).value().trim().to_string(), files: std::mem::take(&mut self.attached) };
        self.composer.update(cx, |composer, cx| composer.set_value("", window, cx));
        Some(draft)
    }

    /// Puts a message that could not be sent back, unless you typed something new.
    fn give_back(&mut self, draft: Draft, problem: String, window: &mut Window, cx: &mut Context<Self>) {
        play(Sound::Error);
        self.show_notice(problem);
        if self.draft_is_empty(cx) {
            self.attached = draft.files;
            self.composer.update(cx, |composer, cx| composer.set_value(draft.text, window, cx));
        }
        cx.notify();
    }

    pub(crate) fn send_from_composer(&mut self, after_turn: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(draft) = self.take_draft(window, cx) else { return };
        play(Sound::Sent);
        let hub = self.hub.clone();
        let existing = self.page().thread_id().map(String::from);
        let after_turn = after_turn && self.shown.composer.running;
        // A worktree is picked for one thread at a time, never left on.
        let own_worktree = std::mem::take(&mut self.home_worktree) && existing.is_none();
        let starts_on = self.home_draft.clone();
        let wanted = NewThread { folder: self.current_folder(), agent_id: starts_on.agent_id.clone(), own_worktree };
        let access = self.access_menu.home_level;
        cx.spawn_in(window, async move |this, cx| {
            let typed = with_references(&draft.text, &draft.files);
            let prompt = composer_input::mention_expand::expand_in_background(cx, typed, wanted.folder.clone()).await;
            let thread_id = match existing {
                Some(thread_id) => thread_id,
                None => match start_thread(&hub, wanted, &draft.text, cx).await {
                    Ok(thread_id) => {
                        chat_transcript::empty_chat_backdrop::next_picture();
                        hub.send(HubCall::ThreadSetAccess { thread_id: thread_id.clone(), level: access });
                        starts_on.apply_to(&hub, &thread_id);
                        let opened = thread_id.clone();
                        let _ = this.update_in(cx, |this, window, cx| this.open_thread(opened, window, cx));
                        thread_id
                    }
                    Err(problem) => {
                        let _ = this.update_in(cx, |this, window, cx| this.give_back(draft, problem, window, cx));
                        return;
                    }
                },
            };
            let call = if after_turn { HubCall::QueueMessage { thread_id, prompt } } else { HubCall::SendMessage { thread_id, prompt } };
            let problem = match hub.call(call).await {
                Ok(answer) => problem_in(&answer),
                Err(error) => Some(error.to_string()),
            };
            if let Some(problem) = problem {
                let _ = this.update_in(cx, |this, window, cx| this.give_back(draft, problem, window, cx));
            }
        })
        .detach();
        cx.notify();
    }

    /// Ctrl+Q: the draft starts as a task of its own in `folder`, on the best free account, without leaving the page.
    pub(crate) fn add_draft_to_queue(&mut self, folder: String, window: &mut Window, cx: &mut Context<Self>) {
        let Some(draft) = self.take_draft(window, cx) else { return };
        play(Sound::Sent);
        self.quick_switch = None;
        let prompt = with_references(&draft.text, &draft.files);
        self.hub.send(HubCall::StartTask { agent_id: "auto".into(), prompt, cwd: Some(folder), model: None, owns: Vec::new(), template: None, parent_thread_id: None });
        cx.notify();
    }
}
