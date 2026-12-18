use super::*;

fn archive_instead_button(view: Entity<MiraiWindow>, thread_ids: Vec<String>) -> Button {
    Button::new("delete-threads-archive").label("Archive instead").outline().on_click(move |_, window, cx| {
        window.close_dialog(cx);
        let thread_ids = thread_ids.clone();
        view.update(cx, |this, cx| this.archive_threads(thread_ids, cx));
    })
}

impl MiraiWindow {
    /// Plain click opens; Ctrl+click adds or removes one; Shift+click picks the range from the last pick.
    pub(super) fn click_thread_row(&mut self, thread_id: String, modifiers: Modifiers, cx: &mut Context<Self>) {
        if modifiers.control || (self.select_mode && !modifiers.shift) {
            match self.picked_threads.iter().position(|id| *id == thread_id) {
                Some(index) => {
                    self.picked_threads.remove(index);
                }
                None => self.picked_threads.push(thread_id.clone()),
            }
            self.pick_anchor = Some(thread_id);
        } else if modifiers.shift {
            let anchor = self.pick_anchor.clone().or_else(|| self.selected_thread.clone()).unwrap_or_else(|| thread_id.clone());
            self.picked_threads = thread_range(&self.visible_thread_order, &anchor, &thread_id);
        } else {
            self.picked_threads.clear();
            self.pick_anchor = Some(thread_id.clone());
            agent::sounds::play(agent::sounds::Sound::ThreadSelect);
            self.open_thread(thread_id, cx);
        }
        if !self.picked_threads.is_empty() {
            self.select_mode = true;
        }
        cx.notify();
    }

    /// The threads a right-click acts on: all picked ones when the clicked row is among them, else just it.
    pub(crate) fn threads_for_menu(&self, clicked: &str) -> Vec<String> {
        if self.picked_threads.iter().any(|id| id == clicked) { self.picked_threads.clone() } else { vec![clicked.to_string()] }
    }

    pub(crate) fn archive_threads(&mut self, thread_ids: Vec<String>, cx: &mut Context<Self>) {
        for thread_id in thread_ids {
            if crate::terminal_thread_rows::raw_id(&thread_id).is_some() {
                self.archive_terminal_thread(&thread_id, cx);
            } else {
                self.hub.send(HubCall::ThreadArchive { thread_id, archived: true });
            }
        }
        self.picked_threads.clear();
        cx.notify();
    }

    pub(crate) fn confirm_delete_threads(&mut self, thread_ids: Vec<String>, window: &mut Window, cx: &mut Context<Self>) {
        let view = cx.entity();
        let count = thread_ids.len();
        agent::sounds::play(agent::sounds::Sound::DialogOpen);
        window.open_dialog(cx, move |dialog, _, _| {
            let view = view.clone();
            let thread_ids = thread_ids.clone();
            dialog
                .title(if count == 1 { "Delete this thread?".to_string() } else { format!("Delete {count} threads?") })
                .child(div().text_sm().child("Their chats are removed from Mirai. Files they changed stay as they are."))
                .footer(
                    gpui_kit::component::dialog::DialogFooter::new()
                        .child(gpui_kit::component::dialog::DialogClose::new().child(Button::new("delete-threads-cancel").label("Cancel").outline()))
                        .child(archive_instead_button(view.clone(), thread_ids.clone()))
                        .child(gpui_kit::component::dialog::DialogAction::new().child(Button::new("delete-threads-ok").label("Delete").danger())),
                )
                .on_ok(move |_, _, cx| {
                    agent::sounds::play(agent::sounds::Sound::Deleted);
                    let started = std::time::Instant::now();
                    view.update(cx, |this, cx| {
                        let hub_ids: Vec<String> = thread_ids.iter().filter(|id| crate::terminal_thread_rows::raw_id(id).is_none()).cloned().collect();
                        if !hub_ids.is_empty() {
                            this.hub.send(HubCall::ThreadDeleteMany { thread_ids: hub_ids });
                        }
                        this.delete_terminal_threads(&thread_ids, cx);
                        this.picked_threads.retain(|id| !thread_ids.contains(id));
                        this.pinned_threads.retain(|id| !thread_ids.contains(id));
                        for thread_id in &thread_ids {
                            this.close_thread_tab(thread_id, cx);
                        }
                        this.exit_select_mode(cx);
                        this.save_sidebar_preferences();
                        if started.elapsed() > std::time::Duration::from_millis(20) {
                            eprintln!("[perf] delete {} threads: dialog ok -> notify {:?}", thread_ids.len(), started.elapsed());
                        }
                    });
                    true
                })
        });
    }

    /// git init with Mirai's .gitignore, a first snapshot commit, then checkpoints on. Off the UI thread.
    pub(crate) fn set_up_git_checkpoints(&mut self, folder: String, cx: &mut Context<Self>) {
        let hub = self.hub.clone();
        hub.read().notice.replace("Setting up git…".to_string());
        let work = cx.background_executor().spawn(async move {
            office::git_checkpoints::init_repo(std::path::Path::new(&folder))?;
            office::git_checkpoints::set_on(&folder, true)
        });
        cx.spawn(async move |this, cx| {
            let result = work.await;
            let message = match &result {
                Ok(()) => "Git set up: first snapshot saved, checkpoints on for this project".to_string(),
                Err(error) => format!("Git setup failed: {error:#}"),
            };
            hub.read().notice.replace(message);
            this.update(cx, |this, cx| {
                if result.is_ok() {
                    // Refresh the git panel so it picks up the new repository
                    this.git_panel.update(cx, |panel, cx| panel.refresh(cx));
                }
                cx.notify();
            }).ok();
        })
        .detach();
        cx.notify();
    }

    pub(crate) fn pick_project_folder(&mut self, cx: &mut Context<Self>) {
        let picked = cx.prompt_for_paths(PathPromptOptions { files: false, directories: true, multiple: false, prompt: Some("Add project".into()) });
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(paths))) = picked.await else { return };
            let Some(folder) = paths.first() else { return };
            let folder = folder.to_string_lossy().into_owned();
            let _ = this.update(cx, |this, cx| this.add_project_folder(folder, cx));
        })
        .detach();
    }

    /// Adds the folder as a project when new, selects it, and offers templates. Off the UI thread.
    pub(crate) fn add_project_folder(&mut self, folder: String, cx: &mut Context<Self>) {
        let hub = self.hub.clone();
        cx.spawn(async move |this, cx| {
            let created = hub.call(HubCall::Project(ProjectCall::Create { folder: folder.clone() })).await;
            let failure = match created {
                Ok(answer) => answer.get("error").and_then(serde_json::Value::as_str).map(String::from),
                Err(error) => Some(format!("{error:#}")),
            };
            if let Some(failure) = failure {
                hub.read().notice.replace(format!("Could not add the project: {failure}"));
                this.update(cx, |_, cx| cx.notify()).ok();
                return;
            }
            let _ = hub.call(HubCall::Project(ProjectCall::Select { folder: folder.clone() })).await;
            crate::projects_view::offer_templates(&this, folder, cx);
        })
        .detach();
    }
}
