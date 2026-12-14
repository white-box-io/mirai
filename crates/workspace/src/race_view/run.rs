use super::*;

impl RaceView {
    pub(super) fn prepare(&mut self, cx: &mut Context<Self>) {
        let (project, race_id, count) = (self.project.clone(), self.race_id.clone(), self.candidates.len());
        cx.spawn(async move |this, cx| {
            let prepared = cx.background_executor().spawn(async move { prepare_worktrees(&project, &race_id, count) }).await;
            let _ = this.update(cx, |this, cx| this.on_prepared(prepared, cx));
        })
        .detach();
    }

    pub(super) fn on_prepared(&mut self, prepared: Result<PreparedWorktrees, String>, cx: &mut Context<Self>) {
        match prepared {
            Err(message) => {
                for candidate in &mut self.candidates {
                    candidate.phase = Phase::Failed(message.clone());
                }
            }
            Ok((base, folders)) => {
                self.base = base;
                for (index, folder) in folders.into_iter().enumerate() {
                    match folder {
                        Ok(folder) => {
                            self.candidates[index].folder = folder;
                            self.start_thread(index, cx);
                        }
                        Err(message) => self.candidates[index].phase = Phase::Failed(message),
                    }
                }
            }
        }
        self.save();
        cx.notify();
    }

    pub(super) fn start_thread(&mut self, index: usize, cx: &mut Context<Self>) {
        let candidate = &self.candidates[index];
        let call = HubCall::StartTask {
            agent_id: candidate.agent_id.clone(),
            prompt: task_prompt(&self.prompt, &candidate.folder),
            cwd: Some(hub::windows_folder(&candidate.folder.to_string_lossy())),
            model: Some(candidate.model.clone()).filter(|model| !model.is_empty()),
            owns: Vec::new(),
            template: None,
            parent_thread_id: None,
        };
        let hub = self.hub.clone();
        cx.spawn(async move |this, cx| {
            let answer = hub.call(call).await;
            let started = match &answer {
                Ok(answer) => match answer.get("threadId").and_then(|value| value.as_str()) {
                    Some(thread_id) => Ok(thread_id.to_string()),
                    None => Err(answer.get("error").and_then(|error| error.as_str()).unwrap_or("could not start").to_string()),
                },
                Err(error) => Err(error.to_string()),
            };
            let _ = this.update(cx, |this, cx| this.on_thread_started(index, started, cx));
        })
        .detach();
    }

    pub(super) fn on_thread_started(&mut self, index: usize, started: Result<String, String>, cx: &mut Context<Self>) {
        let candidate = &mut self.candidates[index];
        match started {
            Ok(thread_id) => {
                candidate.thread_id = Some(thread_id);
                candidate.started = Some(Instant::now());
                candidate.phase = Phase::Working;
            }
            Err(message) => candidate.phase = Phase::Failed(format!("no agent started: {message}")),
        }
        self.save();
        cx.notify();
    }

    /// Looks at every working candidate; true when nothing is left to wait for.
    pub(super) fn poll(&mut self, cx: &mut Context<Self>) -> bool {
        let mut ready: Vec<(usize, Summary)> = Vec::new();
        {
            let hub = self.hub.read();
            for (index, candidate) in self.candidates.iter_mut().enumerate() {
                if !matches!(candidate.phase, Phase::Working) {
                    continue;
                }
                let Some(thread) = candidate.thread_id.as_deref().and_then(|thread_id| hub.thread(thread_id)) else {
                    ready.push((index, Summary::default()));
                    continue;
                };
                let settled = thread_is_settled(thread.turns, thread.state == ThreadState::Running, thread.checks_pending, thread.queued_prompt.is_some() || thread.session_opening);
                if settled {
                    candidate.settled_at.get_or_insert_with(Instant::now);
                    candidate.quiet_polls += 1;
                } else {
                    candidate.settled_at = None;
                    candidate.quiet_polls = 0;
                }
                if candidate.quiet_polls >= QUIET_POLLS {
                    ready.push((index, summary_of(thread, candidate.started, candidate.settled_at)));
                }
            }
        }
        for (index, summary) in ready {
            self.collect(index, summary, cx);
        }
        cx.notify();
        !self.candidates.iter().any(|candidate| matches!(candidate.phase, Phase::Preparing | Phase::Working | Phase::Collecting))
    }

    pub(super) fn collect(&mut self, index: usize, summary: Summary, cx: &mut Context<Self>) {
        let candidate = &mut self.candidates[index];
        candidate.phase = Phase::Collecting;
        let (project, base, folder, branch, number) = (self.project.clone(), self.base.clone(), candidate.folder.clone(), candidate.branch.clone(), candidate.number);
        cx.spawn(async move |this, cx| {
            let files = cx.background_executor().spawn(async move { collect_candidate(&project, &base, &folder, &branch, number) }).await;
            let _ = this.update(cx, |this, cx| {
                this.candidates[index].phase = match files {
                    Ok(files) => Phase::Done { files, summary },
                    Err(message) => Phase::Failed(message),
                };
                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn stop_running_threads(&self) {
        for candidate in self.candidates.iter().filter(|candidate| matches!(candidate.phase, Phase::Working | Phase::Collecting)) {
            if let Some(thread_id) = candidate.thread_id.clone() {
                self.hub.send(HubCall::StopThread { thread_id });
            }
        }
    }

    pub(super) fn any_thread_running(&self) -> bool {
        self.candidates.iter().any(|candidate| matches!(candidate.phase, Phase::Working | Phase::Collecting))
    }
}
