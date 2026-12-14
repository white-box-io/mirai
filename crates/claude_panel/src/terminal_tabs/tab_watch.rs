use super::*;

impl ClaudePanel {
    /// Looks every few seconds for the session Cline creates on the tab's first message, then saves its id
    /// so the tab resumes it after a restart. Stops when found, when the tab is gone, or after half an hour.
    pub(super) fn watch_cline_session(&mut self, tab_number: usize, working_folder: String, since_millis: u64, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            for _ in 0..CLINE_WATCH_TRIES {
                cx.background_executor().timer(CLINE_WATCH_STEP).await;
                let waiting = this.update(cx, |this, _| {
                    let tab = this.terminal_tabs.iter().find(|tab| tab.number == tab_number)?;
                    if tab.cline_session.is_some() {
                        return None;
                    }
                    let taken = this.terminal_tabs.iter().filter_map(|tab| tab.cline_session.clone()).collect::<Vec<_>>();
                    Some((taken, earlier_cline_starts(&this.terminal_tabs, tab_number, &working_folder, since_millis)))
                });
                let Ok(Some((taken, earlier_starts))) = waiting else { return };
                let folder = working_folder.clone();
                let found = cx
                    .background_spawn(async move { cline_sessions::find_new_session(&cline_sessions::sessions_folder(), &folder, since_millis, &earlier_starts, &taken) })
                    .await;
                let Some(found) = found else { continue };
                let claimed = this
                    .update(cx, |this, cx| {
                        let already_claimed = this.terminal_tabs.iter().any(|tab| tab.cline_session.as_deref() == Some(found.id.as_str()));
                        if already_claimed {
                            return false;
                        }
                        let Some(tab) = this.terminal_tabs.iter_mut().find(|tab| tab.number == tab_number && tab.cline_session.is_none()) else { return true };
                        tab.cline_session = Some(found.id);
                        tab.cline_watch = None;
                        tab.current_model = found.model;
                        let thread_id = tab.thread_id.clone();
                        let cline_session = tab.cline_session.clone();
                        if let Some(thread_id) = thread_id {
                            this.save_thread_sessions(&thread_id, None, None, cline_session, cx);
                        }
                        this.save_layout();
                        cx.notify();
                        true
                    })
                    .unwrap_or(true);
                if claimed {
                    return;
                }
            }
        })
        .detach();
    }

    /// The model of a resumed Cline session, read off the UI thread.
    pub(super) fn load_cline_model(&mut self, tab_number: usize, sessions_folder: std::path::PathBuf, session_id: String, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            let model = cx.background_spawn(async move { cline_sessions::session_model(&sessions_folder, &session_id) }).await;
            let _ = this.update(cx, |this, cx| {
                if let Some(tab) = this.terminal_tabs.iter_mut().find(|tab| tab.number == tab_number) {
                    tab.current_model = model;
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// A restored tab gets its process the first time it is shown.
    pub(crate) fn ensure_active_started(&mut self, cx: &mut Context<Self>) {
        let index = self.active_terminal_tab;
        if self.terminal_tabs.get(index).is_some_and(|tab| tab.view.is_none() && !tab.starting) {
            self.start_tab_process(index, cx);
        }
    }

    pub(super) fn focus_active_terminal(&self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(view) = self.terminal_tabs.get(self.active_terminal_tab).and_then(|tab| tab.view.as_ref()) {
            let focus_handle = view.read(cx).focus_handle(cx);
            window.focus(&focus_handle, cx);
        }
    }
}
