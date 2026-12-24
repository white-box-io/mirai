use super::*;

impl Hub {
    /// Show the message now; run it as soon as the session is there. A thread whose account is at (or nearly
    /// at) its limit moves to a free account of the same provider first, instead of failing.

    pub fn submit(&mut self, thread_index: usize, prompt: String) {
        if self.serve_cached_answer(thread_index, &prompt) {
            return;
        }
        let agent_index = self.threads[thread_index].agent_index;
        if self.pool.is_limited(agent_index) || self.nearly_out(agent_index) {
            if let Some(next_agent) = self.free_account_like(agent_index).filter(|next| !self.nearly_out(*next)) {
                self.move_thread(thread_index, next_agent);
                let next_name = self.pool.agent(next_agent).spec.id.clone();
                self.threads[thread_index].items.push(ChatItem::Note(format!("account at its limit → moved to {next_name} before sending")));
            }
        }
        if self.threads[thread_index].review == Review::Waiting {
            self.threads[thread_index].review = Review::FixSent;
        }
        self.count_turn(self.threads[thread_index].agent_index);
        self.begin_check_turn(thread_index);
        let thread = &mut self.threads[thread_index];
        thread.start_turn(&prompt);
        if thread.session_id.is_some() {
            self.run_turn(thread_index, prompt);
        } else {
            thread.queued_prompt = Some(prompt);
            self.open_session(thread_index);
        }
    }

    pub(super) fn run_turn(&mut self, thread_index: usize, prompt: String) {
        // A slash command goes alone, as typed (agents only recognise it that way); rules and carried chat wait for the next message.
        let is_command = prompt.trim_start().starts_with('/');
        let carried = if self.carry_pending[thread_index] && !is_command { self.threads[thread_index].carried_context() } else { None };
        self.carry_pending[thread_index] &= is_command;
        // Before the prompt goes out, so every tool call of this turn is judged by the current access.
        self.sync_session_access(thread_index);
        let mode_to_apply = self.take_asking_mode(thread_index);
        let thread = &self.threads[thread_index];
        let Some(session_id) = thread.session_id.clone() else { return };
        let agent_index = thread.agent_index;
        let is_codex = self.pool.agent(agent_index).spec.protocol == Protocol::Codex;
        let codex_model = if is_codex { thread.wanted_model.clone() } else { None };
        // Only a level this model takes: an old pick (e.g. "minimal") would make Codex refuse the whole turn.
        let codex_effort = if is_codex { thread.wanted_effort.clone().filter(|effort| thread.efforts.is_empty() || thread.efforts.contains(effort)) } else { None };
        // Safety net: if the picked model never reached the agent, set it before this turn.
        let offered = |model: &String| thread.models.iter().any(|(id, _)| id == model);
        let model_to_apply = if is_codex { None } else { thread.wanted_model.clone().filter(offered).filter(|model| thread.model.as_ref() != Some(model)) };
        let model_config_id = thread.model_config_id.clone();
        // Project rules go into a session's first turn only; brain tags apply whenever used.
        let (project_rules, pinned, left_out) = if self.fresh_session[thread_index] && !is_command {
            let known = projects::known_projects(&self.projects, &self.local_project_settings());
            let project_folder = projects::project_of(&thread.cwd, &known).map(|(folder, _)| folder);
            let mut rules = agent::project_memory::session_rules(&self.projects, project_folder.as_deref(), &thread.cwd);
            if let (Some(folder), Some(session_file)) = (&project_folder, &thread.session_file) {
                let path = agent::project_memory::session_file_path(folder, session_file);
                rules.push_str(&format!("\n\n{}", agent::project_memory::session_summary_rule(&path)));
            }
            if let Some(earlier_file) = &thread.continue_from_file {
                rules.push_str(&format!("\n\nRead {earlier_file} first, then continue."));
            }
            // Antigravity accounts run as their own Windows user, which has no developer tools installed.
            if self.pool.agent(thread.agent_index).spec.windows_user.is_some() {
                rules.push_str("\n- Build tools (cargo, rustc, npm) may be missing in your account. If a command is not found, do not install anything: say so, check your code by reading it, and leave building and testing to the user or the thread that started you.");
            }
            let pinned_files = brain::pinned_files_for_folder(&self.projects, &thread.cwd);
            let (kept, left_out) = agent::project_memory::pinned_within_budget(agent::project_memory::estimate_tokens(&rules), &pinned_files);
            (rules, brain::pinned_mentions(&kept), left_out)
        } else {
            (String::new(), String::new(), Vec::new())
        };
        if !left_out.is_empty() {
            let names: Vec<String> = left_out.iter().map(|file| std::path::Path::new(file).file_name().unwrap_or_default().to_string_lossy().into_owned()).collect();
            self.threads[thread_index].items.push(ChatItem::Note(format!("left out of memory (over {} tokens): {}", agent::project_memory::SESSION_BUDGET_TOKENS, names.join(", "))));
        }
        if self.fresh_session[thread_index] && !is_command {
            self.threads[thread_index].continue_from_file = None;
        }
        self.fresh_session[thread_index] &= is_command;
        let team_notes = if is_command { None } else { self.take_team_notes_for(thread_index) };
        let thread = &self.threads[thread_index];
        let attachments = if is_command { Vec::new() } else { attachments::find_in(&format!("{prompt}{pinned}"), &thread.cwd) };
        if is_command && prompt.trim_start().starts_with("/compact") {
            self.delta_tracker.forget_thread(&thread.id);
        }
        if self.delta_sessions.get(&thread.id) != Some(&session_id) || !agent::context_prefs::delta_enabled() {
            self.delta_tracker.forget_thread(&thread.id);
            self.delta_sessions.insert(thread.id.clone(), session_id.clone());
        }
        let attachments = if is_codex || attachments.is_empty() || !agent::context_prefs::delta_enabled() {
            delta_attach::Applied { attachments, notes: String::new() }
        } else {
            delta_attach::apply(&mut self.delta_tracker, &thread.id, &thread.cwd, attachments)
        };
        let (attachments, delta_notes) = (attachments.attachments, attachments.notes);
        let is_first_message = !is_command && thread.items.iter().filter(|item| matches!(item, ChatItem::User(_))).count() <= 1;
        let outline_request = if is_first_message { repo_outline::request_for(&thread.cwd) } else { None };
        let full_prompt = if is_command { prompt.trim().to_string() } else { format!("{}{}", carried.unwrap_or_default(),brain::with_brain_notes(&prompt, &project_rules)) };
        let full_prompt = if delta_notes.is_empty() { full_prompt } else { format!("{full_prompt}\n\n{delta_notes}") };
        let full_prompt = if is_first_message { format!("{}{full_prompt}", self.lessons_block_for(&thread.cwd)) } else { full_prompt };
        let full_prompt = match team_notes { Some(notes) => format!("{notes}\n\n{full_prompt}"), None => full_prompt };
        if !attachments.is_empty() {
            let names: Vec<String> =
                attachments.iter().map(|attachment| attachment.path.file_name().unwrap_or_default().to_string_lossy().into_owned()).collect();
            self.threads[thread_index].items.push(ChatItem::Note(format!("attached: {}", names.join(", "))));
        }
        let pool = self.pool.clone();
        let messages = self.messages.clone();
        let checkpoint = { let thread = &self.threads[thread_index]; (thread.cwd.clone(), thread.title.clone(), thread.id.clone()) };
        let generation = self.threads[thread_index].turn_generation;
        let restore_point = self.threads[thread_index].turn_prompt_index().map(|turn| (checkpoint.0.clone(), checkpoint.2.clone(), turn));
        let stop = Arc::new(tokio::sync::Notify::new());
        self.stop_signals.insert(checkpoint.2.clone(), stop.clone());
        let agent_name = self.pool.agent(agent_index).spec.id.clone();
        tokio::spawn(async move {
            let turn_started = std::time::Instant::now();
            let thread_id = checkpoint.2.clone();
            let before = checkpoint.clone();
            // The agent starts while the checkpoints and the outline are made; a stop cancels the wait for both.
            let prepare_prompt = async {
                let before_commit = tokio::task::spawn_blocking(move || office::git_checkpoints::before_turn(&before.0, &before.1, &before.2));
                let restore = tokio::task::spawn_blocking(move || {
                    if let Some((folder, thread_id, turn)) = restore_point {
                        agent::checkpoints::take(&folder, &thread_id, turn);
                    }
                });
                let _ = tokio::join!(before_commit, restore);
                agent::timing::log("checkpoints_done", turn_started, &thread_id, &agent_name);
                match outline_request {
                    Some(request) => format!("{}{full_prompt}", repo_outline::block_for(request).await),
                    None => full_prompt,
                }
            };
            let outcome = async {
                let prepared = tokio::select! {
                    prepared = async { tokio::join!(prepare_prompt, pool.checkout(agent_index)) } => prepared,
                    _ = stop.notified() => return Ok("cancelled".to_string()),
                };
                let (full_prompt, connection) = prepared;
                let connection = connection?;
                agent::timing::log("checkout_done", turn_started, &thread_id, &agent_name);
                if let Some(model) = &model_to_apply {
                    let _ = connection.set_model(&session_id, model, model_config_id.as_deref()).await;
                    agent::timing::log("set_model_done", turn_started, &thread_id, &agent_name);
                }
                if let Some((mode_id, mode_config_id)) = &mode_to_apply {
                    let _ = connection.set_mode(&session_id, mode_id, mode_config_id.as_deref()).await;
                }
                agent::timing::expect_first_chunk(&session_id, turn_started, format!("thread={thread_id} agent={agent_name}"));
                let turn = TurnInput { text: &full_prompt, model: codex_model.as_deref(), effort: codex_effort.as_deref(), attachments: &attachments };
                let prompt = connection.prompt(&session_id, turn);
                tokio::pin!(prompt);
                tokio::select! {
                    outcome = &mut prompt => outcome,
                    _ = stop.notified() => stop_prompt(&pool, agent_index, &connection, &session_id, prompt).await,
                }
            }
            .await;
            pool.release(agent_index);
            agent::timing::log("turn_end", turn_started, &thread_id, &agent_name);
            let _ = tokio::task::spawn_blocking(move || office::git_checkpoints::after_turn(&checkpoint.0, &checkpoint.1, &checkpoint.2)).await;
            let failure = match outcome {
                Ok(stop_reason) if stop_reason == "end_turn" || stop_reason == "cancelled" => None,
                Ok(stop_reason) => Some(format!("stopped: {stop_reason}")),
                Err(error) => Some(error.to_string()),
            };
            let _ = messages.send(HubMessage::TurnDone { thread_index, generation, failure });
        });
    }
}
