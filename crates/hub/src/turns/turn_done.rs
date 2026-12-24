use super::*;

fn notice_text(title: &str, body: &str) -> String {
    if body.trim().is_empty() { title.to_string() } else { format!("{title}: {body}") }
}

impl Hub {
    pub(crate) fn on_turn_done(&mut self, thread_index: usize, generation: u64, failure: Option<String>) {
        let Some(thread) = self.threads.get_mut(thread_index) else { return };
        // A turn you stopped was already closed; its late end must not touch a newer turn.
        if thread.turn_generation != generation || thread.state != ThreadState::Running {
            return;
        }
        self.stop_signals.remove(&thread.id);
        let thread = &mut self.threads[thread_index];
        let hit_limit = failure.as_deref().is_some_and(|failure| self.pool.note_failure(thread.agent_index, failure));
        let ok = failure.is_none();
        let stopped_to_steer = thread.steering;
        thread.finish_turn(failure);
        // Not the end of the work: the agent goes on with your message, so no sound, review or checks yet.
        if ok && stopped_to_steer && self.has_live_to_send(thread_index) {
            self.pending_answer_keys.remove(&self.threads[thread_index].id);
            self.send_live_now(thread_index);
            self.save();
            return;
        }
        self.settle_live_inbox(thread_index, true);
        if ok && !self.routes.contains_key(&self.threads[thread_index].id) {
            self.remember_answer(thread_index);
        } else {
            self.pending_answer_keys.remove(&self.threads[thread_index].id);
        }
        let thread = &mut self.threads[thread_index];
        // New files can arrive without a diff (shell or a plain write), so touched files count too.
        // Only a thread started by another thread waits for review; one you started yourself has no reviewer.
        let waits_for_review = ok && thread.parent_thread_id.is_some() && (!thread.changes.is_empty() || !thread.files_touched.is_empty());
        agent::sounds::play(match (ok, waits_for_review) {
            (false, _) => agent::sounds::Sound::Error,
            (true, true) => agent::sounds::Sound::WorkerDone,
            (true, false) => agent::sounds::Sound::ReplyDone,
        });
        if waits_for_review {
            thread.review = Review::Waiting;
        }
        if ok {
            agent::todos::finish_for_thread(&thread.cwd, &thread.id);
        }
        if !hit_limit {
            self.after_turn_plan_mode(thread_index, ok);
            self.team_after_turn(thread_index, ok);
        }
        self.log_turn(thread_index, ok, hit_limit);
        self.refresh_disk_diffs(thread_index, true);
        if !hit_limit {
            self.continue_chain(thread_index, ok);
        }
        if hit_limit {
            self.routes.remove(&self.threads[thread_index].id);
            let agent_id = self.pool.agent(self.threads[thread_index].agent_index).spec.id.clone();
            let title = self.threads[thread_index].title.clone();
            self.show_notice(&format!("{agent_id} hit its limit"), &title);
            self.retry_on_free_account(thread_index);
        } else {
            self.after_turn(thread_index);
            self.advance_route(thread_index, ok);
            self.send_follow_ups(thread_index);
            if ok {
                self.start_project_checks(thread_index);
            }
            if waits_for_review {
                self.wake_parent_for_review(thread_index);
            }
        }
        self.save();
    }

    /// Tells the thread that started this one that its work is ready. A parent that is gone leaves the review to you.
    pub(super) fn wake_parent_for_review(&mut self, thread_index: usize) {
        let thread = &self.threads[thread_index];
        if thread.review != Review::Waiting {
            return;
        }
        let Some(parent_id) = crate::family::parent_is_live(&self.threads, thread).map(|parent| parent.id.clone()) else { return };
        let note = format!("Worker \"{}\" (thread {}) finished and waits for your review. Read it with thread_read or thread_diff; send problems back with review_fix.", thread.title, thread.id);
        self.send_internal_message(parent_id, note);
    }

    /// The messages queued while the turn ran go as one, when nothing else has started on the thread.
    pub(crate) fn send_follow_ups(&mut self, thread_index: usize) {
        let Some(thread) = self.threads.get_mut(thread_index) else { return };
        if thread.is_busy() {
            return;
        }
        // A message in flight may still be taken; sending it here too would deliver it twice.
        if thread.live_inbox.iter().any(agent::thread::LiveItem::is_sending) {
            self.after_steer.insert(thread.id.clone(), AfterSteer::Everything);
            return;
        }
        let Some(prompt) = thread.take_follow_ups() else { return };
        self.submit(thread_index, prompt);
    }

    pub(super) fn log_turn(&self, thread_index: usize, ok: bool, limited: bool) {
        let thread = &self.threads[thread_index];
        let spec = &self.pool.agent(thread.agent_index).spec;
        let reads = thread.read_counts();
        agent::turn_log::append(&agent::turn_log::TurnRecord {
            ended_at: std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|elapsed| elapsed.as_secs()).unwrap_or(0),
            thread_id: thread.id.clone(),
            agent_id: spec.id.clone(),
            provider: spec.provider.clone(),
            model: thread.model.clone().unwrap_or_default(),
            seconds: thread.last_turn.map(|took| took.as_secs_f32()).unwrap_or(0.0),
            ok,
            turn: thread.turns,
            files_changed: thread.changes.len().max(thread.files_touched.len()),
            tool_calls: reads.tool_calls,
            reads: reads.reads,
            unique_reads: reads.unique_files,
            rereads: reads.rereads,
            read_bytes: reads.read_bytes,
            limited,
        });
    }

    /// Logs the event. Callers that can borrow the hub mutably use `show_notice` to reach the status bar.
    /// Mirai uses its own notice and sounds, not Windows notifications.
    pub(crate) fn notify_user(&self, title: &str, body: &str) {
        eprintln!("mirai: {}", notice_text(title, body));
    }

    pub(crate) fn show_notice(&mut self, title: &str, body: &str) {
        self.notice = Some(notice_text(title, body));
    }

    /// Stop works even when the agent is frozen: the thread is free at once, the running turn is told to
    /// stop, and an agent that does not stop within a few seconds is restarted.
    pub fn cancel_turn(&mut self, thread_index: usize) {
        let Some(thread) = self.threads.get_mut(thread_index) else { return };
        if !thread.is_busy() {
            return;
        }
        let waited_for_session = thread.queued_prompt.take().is_some();
        self.pending_answer_keys.remove(&thread.id);
        self.routes.remove(&thread.id);
        thread.turn_generation += 1;
        thread.finish_turn(None);
        self.settle_live_inbox(thread_index, true);
        let thread = &mut self.threads[thread_index];
        thread.items.push(ChatItem::Note(if waited_for_session { "stopped while the session was opening".into() } else { "stopped by you".into() }));
        if let Some(stop) = self.stop_signals.remove(&thread.id) {
            stop.notify_one();
        }
        self.save();
    }
}
