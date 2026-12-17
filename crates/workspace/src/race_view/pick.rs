use super::*;

impl RaceView {
    pub(super) fn use_candidate(&mut self, index: usize, cx: &mut Context<Self>) {
        let Some(candidate) = self.candidates.get(index) else { return };
        let has_changes = matches!(&candidate.phase, Phase::Done { files, .. } if !files.is_empty());
        if self.busy || !has_changes {
            return;
        }
        self.busy = true;
        self.notice = Some("Applying the changes...".into());
        cx.notify();
        let (project, base, branch, race_id) = (self.project.clone(), self.base.clone(), candidate.branch.clone(), self.race_id.clone());
        let message = format!("Mirai race: {} ({})", first_line(&self.prompt), candidate.agent_name);
        let winner_thread = candidate.thread_id.clone();
        let winner_link = self.todo_id.zip(winner_thread.clone());
        cx.spawn(async move |this, cx| {
            let (apply_project, apply_message) = (project.clone(), message.clone());
            let applied = cx.background_executor().spawn(async move { race_git::apply_candidate(&apply_project, &base, &branch, &apply_message) }).await;
            match applied {
                Err(error) => {
                    let _ = this.update(cx, |this, cx| {
                        this.busy = false;
                        this.notice = Some(error.text());
                        cx.notify();
                    });
                }
                Ok(done) => {
                    let main_folder = project.to_string_lossy().into_owned();
                    let wait_for_stop = this.update(cx, |this, _| {
                        this.stop_running_threads();
                        this.archive_candidate_threads(winner_thread.as_deref());
                        if let Some(thread_id) = winner_thread.clone() {
                            this.hub.send(HubCall::ThreadSetCwd { thread_id, cwd: main_folder });
                        }
                        this.any_thread_running()
                    });
                    let removed_id = race_id.clone();
                    let removed = cx.background_executor().spawn(async move { remove_after_stop(&project, &race_id, wait_for_stop.unwrap_or(false)) }).await;
                    race_store::remove(&removed_id);
                    let note = match removed {
                        Ok(()) => format!("{done}. Race worktrees removed."),
                        Err(problem) => format!("{done}. Could not remove everything: {problem}"),
                    };
                    if let Ok(mirai) = this.read_with(cx, |this, _| this.mirai.clone()) {
                        let _ = mirai.update(cx, |mirai, cx| mirai.finish_race(&removed_id, note, winner_link, cx));
                    }
                }
            }
        })
        .detach();
    }

    pub(super) fn discard_all(&mut self, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        self.busy = true;
        self.notice = Some("Removing the race worktrees...".into());
        self.stop_running_threads();
        self.archive_candidate_threads(None);
        cx.notify();
        let (project, race_id, wait_for_stop) = (self.project.clone(), self.race_id.clone(), self.any_thread_running());
        cx.spawn(async move |this, cx| {
            let removed_id = race_id.clone();
            let removed = cx.background_executor().spawn(async move { remove_after_stop(&project, &race_id, wait_for_stop) }).await;
            race_store::remove(&removed_id);
            let note = match removed {
                Ok(()) => "Race discarded. Your project is unchanged.".to_string(),
                Err(problem) => format!("Race discarded, but not everything was removed: {problem}"),
            };
            if let Ok(mirai) = this.read_with(cx, |this, _| this.mirai.clone()) {
                let _ = mirai.update(cx, |mirai, cx| mirai.finish_race(&removed_id, note, None, cx));
            }
        })
        .detach();
    }

    /// Candidate threads leave the thread list, except the winner's.
    pub(super) fn archive_candidate_threads(&self, keep: Option<&str>) {
        for thread_id in self.candidates.iter().filter_map(|candidate| candidate.thread_id.clone()).filter(|thread_id| Some(thread_id.as_str()) != keep) {
            self.hub.send(HubCall::ThreadArchive { thread_id, archived: true });
        }
    }

    pub(super) fn open_diff(&mut self, index: usize, path: String, window: &mut Window, cx: &mut Context<Self>) {
        let Some(candidate) = self.candidates.get(index) else { return };
        let (project, base, branch) = (self.project.clone(), self.base.clone(), candidate.branch.clone());
        let file_path = path.clone();
        cx.spawn_in(window, async move |this, cx| {
            let (before, after) = cx.background_executor().spawn(async move { (race_git::file_at(&project, &base, &file_path), race_git::file_at(&project, &branch, &file_path)) }).await;
            let _ = this.update_in(cx, |this, window, cx| {
                let rows = office::side_by_side::align_lines(&before, &after);
                let diff = cx.new(|cx| DiffView::local(rows, path.clone(), this.mirai.clone(), cx));
                open_diff_dialog(diff, "Candidate changes".to_string(), window, cx);
            });
        })
        .detach();
    }

    pub(super) fn render_candidate(&self, index: usize, candidate: &Candidate, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme().clone();
        let status = match &candidate.phase {
            Phase::Preparing => "Setting up...".to_string(),
            Phase::Working => "Working...".to_string(),
            Phase::Collecting => "Collecting changes...".to_string(),
            Phase::Done { summary, .. } if summary.thread_failed => "Stopped with an error".to_string(),
            Phase::Done { .. } => "Ready".to_string(),
            Phase::Failed(message) => format!("Failed: {message}"),
        };
        let failed = matches!(candidate.phase, Phase::Failed(_));
        let detail_line = |text: String| div().min_w_0().truncate().text_xs().text_color(theme.muted_foreground).child(text);
        let mut card = v_flex().gap_1p5().p_3().rounded(tokens::radius_sm()).border_1().border_color(theme.border).child(
            h_flex()
                .gap_2()
                .items_center()
                .child(div().flex_1().min_w_0().truncate().text_sm().font_weight(FontWeight::SEMIBOLD).child(format!("{}. {}", candidate.number, candidate.agent_name)))
                .child(div().flex_none().max_w_1_2().truncate().text_xs().text_color(if failed { theme.danger } else { theme.muted_foreground }).child(status)),
        );
        if let Phase::Done { files, summary } = &candidate.phase {
            let paths: Vec<String> = files.iter().take(MAX_FILES_IN_MENU).map(|file| file.path.clone()).collect();
            let has_changes = !files.is_empty();
            let view = cx.entity();
            let diff_button = Button::new(SharedString::from(format!("race-diff-{index}"))).outline().label("Open diff").disabled(!has_changes).dropdown_menu(move |menu, _, _| {
                let mut menu = ui::picker_menu(menu).min_w(px(220.));
                for path in &paths {
                    let (view, path) = (view.clone(), path.clone());
                    menu = menu.item(PopupMenuItem::new(path.clone()).on_click(move |_, window, cx| view.update(cx, |this, cx| this.open_diff(index, path.clone(), window, cx))));
                }
                menu
            });
            let use_button = Button::new(SharedString::from(format!("race-use-{index}"))).primary().label("Use this").disabled(!has_changes || self.busy).on_click(cx.listener(move |this, _, _, cx| this.use_candidate(index, cx)));
            card = card
                .child(detail_line(metrics_line(summary)))
                .child(detail_line(checks_line(&summary.checks)))
                .child(detail_line(stats_line(files)))
                .child(h_flex().gap_2().justify_end().child(diff_button).child(use_button));
        }
        card
    }
}
