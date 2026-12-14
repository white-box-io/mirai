use super::*;

impl ClaudePanel {
    /// The tabs and the Chat/Terminal choice from the last close.
    pub(crate) fn restore_saved_tabs(&mut self) {
        let saved = saved_sessions::load();
        self.terminal_tabs = saved.tabs.iter().filter_map(restored_tab).collect();
        self.terminal_counter = self.terminal_tabs.iter().map(|tab| tab.number).max().unwrap_or(0);
        self.active_terminal_tab = saved.active_tab.min(self.terminal_tabs.len().saturating_sub(1));
        if saved.showing_terminal {
            self.tab = crate::LeaderTab::Terminal;
        }
    }

    /// Writes the panel layout; called after every change to the tabs or the Chat/Terminal choice.
    pub(crate) fn save_layout(&self) {
        if !self.persists {
            return;
        }
        saved_sessions::save(&SavedPanel {
            showing_terminal: self.tab == crate::LeaderTab::Terminal,
            active_tab: self.active_terminal_tab,
            tabs: self.terminal_tabs.iter().filter(|tab| tab.custom.is_none()).map(saved_tab).collect(),
        });
    }

    /// The project of the current working folder; the folder itself when it is not a saved project.
    pub(crate) fn current_project(&self) -> Option<SessionProject> {
        let hub = self.hub.read();
        let working_folder = if self.active_folder.is_empty() { hub.working_folder.clone() } else { self.active_folder.clone() };
        if working_folder.is_empty() {
            return None;
        }
        let project = hub.project_for_folder(&working_folder);
        Some(project.unwrap_or_else(|| (working_folder.clone(), agent::projects::short_folder_name(&working_folder))))
    }

    /// Starts the tab's CLI process. False (with `terminal_error` set) when the command cannot be built.
    pub(super) fn start_tab_process(&mut self, index: usize, cx: &mut Context<Self>) -> bool {
        let Some(tab) = self.terminal_tabs.get(index) else { return false };
        if let Some(custom) = &tab.custom {
            let command = custom.command.clone();
            let view = cx.new(|cx| terminal::TerminalView::new(command, cx));
            let subscription = cx.subscribe(&view, |_, _, _: &terminal::TerminalEvent, cx| cx.notify());
            let tab = &mut self.terminal_tabs[index];
            tab.view = Some(view);
            tab._subscription = Some(subscription);
            self.terminal_error = None;
            return true;
        }
        match claude_session_to_check(tab) {
            Some(session_id) => {
                self.start_after_resume_check(index, session_id, cx);
                true
            }
            None => {
                let resume = resume_without_disk_check(tab);
                self.launch_tab_process(index, resume, cx)
            }
        }
    }

    /// Looks for the Claude transcript off the UI thread, then starts the tab's process.
    pub(super) fn start_after_resume_check(&mut self, index: usize, session_id: String, cx: &mut Context<Self>) {
        let Some(tab) = self.terminal_tabs.get_mut(index) else { return };
        tab.starting = true;
        let tab_number = tab.number;
        cx.spawn(async move |this, cx| {
            let transcript_exists = cx.background_spawn(async move { saved_sessions::claude_session_exists(&session_id) }).await;
            let _ = this.update(cx, |this, cx| {
                let Some(index) = this.terminal_tabs.iter().position(|tab| tab.number == tab_number) else { return };
                this.terminal_tabs[index].starting = false;
                if this.terminal_tabs[index].view.is_none() {
                    this.launch_tab_process(index, transcript_exists, cx);
                    cx.notify();
                }
            });
        })
        .detach();
    }

    pub(super) fn launch_tab_process(&mut self, index: usize, resume: bool, cx: &mut Context<Self>) -> bool {
        let Some(tab) = self.terminal_tabs.get(index) else { return false };
        let folder = match &tab.project {
            Some((folder, _)) => folder.clone(),
            None => self.hub.read().working_folder.clone(),
        };
        let leader_note = leader_note_for(tab.project.as_ref());
        let cline_options = (tab.cli == LeaderCli::Cline).then(cline_sessions::leader_options);
        let sessions_folder = cline_sessions::sessions_folder();
        let cline_session = tab.cline_session.clone().filter(|id| cline_sessions::session_exists(&sessions_folder, id));
        let launch = LeaderLaunch {
            cli: tab.cli,
            account: tab.account.as_ref(),
            working_folder: &folder,
            leader_note: &leader_note,
            session_number: tab.number,
            scope_folder: tab.project.as_ref().map(|(folder, _)| folder.as_str()),
            claude_session: tab.claude_session.as_deref(),
            cline_session: cline_session.as_deref(),
            resume,
            cline_options: cline_options.as_ref(),
        };
        let cli = tab.cli;
        match adapter::leader_cli_command(&launch) {
            Ok(command) => {
                let view = cx.new(|cx| terminal::TerminalView::new(command, cx));
                let subscription = cx.subscribe(&view, |_, _, _: &terminal::TerminalEvent, cx| cx.notify());
                let resumed = launch.resume && cline_session.is_some();
                let tab = &mut self.terminal_tabs[index];
                tab.view = Some(view);
                tab._subscription = Some(subscription);
                tab.resume_on_start = false;
                let tab_number = tab.number;
                if cli == LeaderCli::Cline && !resumed {
                    tab.cline_session = None;
                    tab.current_model = None;
                    let started_at = cline_sessions::now_millis();
                    tab.cline_watch = Some((folder.clone(), started_at));
                    self.watch_cline_session(tab_number, folder.clone(), started_at, cx);
                } else if let Some(session_id) = cline_session.filter(|_| resumed) {
                    self.load_cline_model(tab_number, sessions_folder, session_id, cx);
                }
                self.sync_terminal_thread(index, &folder, cx);
                self.terminal_error = None;
                true
            }
            Err(error) => {
                self.terminal_error = Some(format!("could not start {}: {error:#}", cli.label()));
                false
            }
        }
    }

    /// Creates the tab's terminal thread on first start, or refreshes its session ids.
    pub(super) fn sync_terminal_thread(&mut self, index: usize, folder: &str, cx: &mut Context<Self>) {
        if !self.persists {
            return;
        }
        let Some(tab) = self.terminal_tabs.get(index) else { return };
        let stored = tab.thread_id.clone().and_then(|thread_id| self.terminal_store.get(&thread_id));
        if let Some(thread) = stored {
            let (claude, codex, cline) = (tab.claude_session.clone(), tab.codex_session.clone(), tab.cline_session.clone());
            self.save_thread_sessions(&thread.id, claude, codex, cline, cx);
            return;
        }
        let Some(tab) = self.terminal_tabs.get_mut(index) else { return };
        let project_name = match &tab.project {
            Some((_, name)) => name.clone(),
            None => agent::projects::short_folder_name(folder),
        };
        let title = format!("{} · {project_name}", tab.cli.label());
        let mut thread = crate::terminal_threads::TerminalThread::new(tab.cli.label(), folder, &project_name, &title);
        if let Some(existing_id) = &tab.thread_id {
            thread.id = existing_id.clone();
        }
        thread.claude_session = tab.claude_session.clone();
        thread.codex_session = tab.codex_session.clone();
        thread.cline_session = tab.cline_session.clone();
        tab.thread_id = Some(thread.id.clone());
        self.terminal_store.upsert(thread);
        self.terminal_store.save_later(cx);
        self.save_layout();
    }

    /// Updates the stored thread's session ids in memory and writes the list in the background, only when something changed.
    pub(super) fn save_thread_sessions(&mut self, thread_id: &str, claude: Option<String>, codex: Option<String>, cline: Option<String>, cx: &mut Context<Self>) {
        if self.terminal_store.set_sessions(thread_id, claude, codex, cline) {
            self.terminal_store.save_later(cx);
        }
    }
}
