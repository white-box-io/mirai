use super::*;

impl MiraiWindow {
    pub fn open_thread(&mut self, thread_id: String, cx: &mut Context<Self>) {
        self.add_thread_tab(&thread_id);
        self.selected_thread = Some(thread_id);
        self.chat_open = true;
        // A thread tab clicked while an extension tab was active: the chat shows again, the extension tab stays.
        self.show_chat_over_dock_ext();
        self.show_changes = false;
        self.last_item_count = 0;
        self.mark_open_thread_seen();
        cx.notify();
    }

    /// Tells the hub the shown thread is read, when this window is in front and it has news.
    pub(crate) fn mark_open_thread_seen(&self) {
        if !self.main_window_active {
            return;
        }
        let Some(thread_id) = self.selected_thread.clone() else { return };
        let unseen = self.hub.read().thread(&thread_id).is_some_and(|thread| thread.seen_turns != Some(thread.turns));
        if unseen {
            self.hub.send(HubCall::ThreadSeen { thread_id });
        }
    }

    /// Proactively opens the shown worker thread's session so models and modes are loaded
    /// before the user clicks the model/mode/effort pills.
    /// Called once per thread; re-warms only if the thread changes.
    pub(super) fn warm_shown_worker(&mut self, cx: &mut Context<Self>) {
        let Some(thread_id) = self.selected_thread.clone() else { return };
        if self.warmed_worker_thread.as_ref() == Some(&thread_id) {
            return;
        }
        let hub = self.hub.read();
        let needs_session = hub.thread(&thread_id).is_some_and(|thread| {
            thread.session_id.is_none() && !thread.session_opening
        });
        drop(hub);
        if needs_session {
            self.warmed_worker_thread = Some(thread_id.clone());
            self.hub.send(HubCall::ThreadWarm { thread_id });
            cx.notify();
        }
    }

    pub fn open_accounts(&mut self, cx: &mut Context<Self>) {
        self.accounts_ui.selected = None;
        self.open_settings(SettingsTab::Accounts, cx);
    }

    /// New thread in the working folder (or `folder`), on the default agent.
    pub fn new_thread(&mut self, folder: Option<String>, cx: &mut Context<Self>) {
        agent::sounds::play(agent::sounds::Sound::NewThread);
        let hub = self.hub.clone();
        cx.spawn(async move |this, cx| {
            let Ok(answer) = hub.call(HubCall::NewThread { agent_id: None, cwd: folder }).await else { return };
            let Some(thread_id) = answer.get("threadId").and_then(|id| id.as_str()).map(String::from) else {
                let message = answer.get("error").and_then(|error| error.as_str()).unwrap_or("could not open a thread").to_string();
                hub.read_notice(message);
                return;
            };
            let _ = this.update(cx, |this, cx| {
                this.open_thread(thread_id, cx);
                this.composer_focus_wanted.set(true);
            });
        })
        .detach();
    }

    pub(crate) fn send_message(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let text = self.composer.read(cx).value().trim().to_string();
        if text.is_empty() {
            return;
        }
        self.composer.update(cx, |composer, cx| composer.set_value("", window, cx));
        agent::sounds::play(agent::sounds::Sound::Sent);
        let hub = self.hub.clone();
        let selected = self.selected_thread.clone();
        let mention_folder = self.mention_folder();
        let draft_routing = self.draft_routing.take();
        let starts_on = self.draft_choice.clone();
        cx.spawn(async move |this, cx| {
            let text = mention_expand::expand_in_background(cx, text, mention_folder).await;
            let thread_id = match selected {
                Some(thread_id) => thread_id,
                None => {
                    empty_chat_backdrop::next_picture();
                    let Ok(answer) = hub.call(HubCall::NewThread { agent_id: starts_on.agent_id.clone(), cwd: None }).await else { return };
                    let Some(thread_id) = answer.get("threadId").and_then(|id| id.as_str()).map(String::from) else {
                        hub.read_notice(answer.get("error").and_then(|error| error.as_str()).unwrap_or("could not open a thread").to_string());
                        return;
                    };
                    starts_on.apply_to(&hub, &thread_id);
                    let opened = thread_id.clone();
                    let _ = this.update(cx, |this, cx| this.open_thread(opened, cx));
                    if let Some(on) = draft_routing {
                        let _ = hub.call(HubCall::ThreadSetRouting { thread_id: thread_id.clone(), on }).await;
                    }
                    thread_id
                }
            };
            if let Ok(answer) = hub.call(HubCall::SendMessage { thread_id, prompt: text }).await {
                if let Some(error) = answer.get("error").and_then(|error| error.as_str()) {
                    hub.read_notice(error.to_string());
                }
            }
        })
        .detach();
    }
}
