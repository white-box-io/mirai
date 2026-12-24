use super::*;

impl MiraiWindow {
    pub(super) fn sidebar_layout(&mut self, search: &str) -> std::rc::Rc<SidebarLayout> {
        let key = SidebarKey {
            search: search.to_string(),
            selected_thread: self.selected_thread.clone(),
            sort_by_name: self.sort_projects_by_name,
            show_all_projects: self.show_all_projects,
            detailed_threads: self.detailed_threads,
            project_root: self.project_root.to_string(),
            expanded_thread_lists: self.expanded_thread_lists.clone(),
            folded_groups: self.folded_groups.clone(),
            hub_revision: self.hub.revision(),
        };
        if let Some((cached_key, built_at, layout)) = &self.sidebar_cache
            && *cached_key == key
            && built_at.elapsed() < SIDEBAR_LAYOUT_MAX_AGE
        {
            return layout.clone();
        }
        let started = std::time::Instant::now();
        let layout = std::rc::Rc::new(self.build_sidebar_layout(search));
        if started.elapsed() > std::time::Duration::from_millis(20) {
            eprintln!("[perf] sidebar layout built in {:?} ({} projects)", started.elapsed(), layout.rows.len());
        }
        self.sidebar_cache = Some((key, std::time::Instant::now(), layout.clone()));
        layout
    }

    pub(super) fn build_sidebar_layout(&mut self, search: &str) -> SidebarLayout {
        let mut rows = self.sidebar_rows(search);
        group_threads(&mut rows);
        if self.sort_projects_by_name {
            rows.sort_by_key(|project| project.title.to_lowercase());
        }
        let pinned: Vec<ThreadRow> = rows.iter().flat_map(|project| project.threads.iter()).filter(|thread| thread.pinned).cloned().collect();
        for project in rows.iter_mut() {
            project.threads.retain(|thread| !thread.pinned);
            let (grouped, rest) = super::groups::split_into_groups(std::mem::take(&mut project.threads), &project.group_list);
            project.grouped = grouped;
            project.threads = rest;
        }
        let focus = self.is_focus_mode(search);
        if focus {
            rows.retain(|project| project.is_working_folder);
        }
        let shown_counts: Vec<usize> = rows.iter().map(|project| if focus { project.threads.len() } else { self.shown_thread_count(project, !search.is_empty()) }).collect();
        self.visible_thread_order = pinned
            .iter()
            .map(|thread| thread.id.clone())
            .chain(rows.iter().zip(&shown_counts).filter(|(project, _)| focus || !project.folded).flat_map(|(project, count)| {
                let grouped = project.grouped.iter().filter(|block| !self.is_group_folded(&block.group.id)).flat_map(|block| block.threads.iter());
                grouped.chain(project.threads.iter().take(*count)).map(|thread| thread.id.clone()).collect::<Vec<_>>()
            }))
            .collect();
        SidebarLayout { pinned, rows, shown_counts }
    }

    /// Only the working project's threads are listed, without project headings.
    pub(super) fn is_focus_mode(&self, search: &str) -> bool {
        !self.show_all_projects && search.is_empty()
    }

    pub(super) fn sidebar_rows(&self, search: &str) -> Vec<ProjectRow> {
        let hub = self.hub.read();
        let detailed = self.detailed_threads;
        hub.project_groups(search)
            .into_iter()
            .map(|group| ProjectRow {
                folded: search.is_empty() && hub.is_folded(&group.folder),
                is_working_folder: agent::projects::same_folder(&group.folder, &self.project_root),
                threads: group
                    .threads
                    .iter()
                    .map(|&thread_index| {
                        let thread = &hub.threads[thread_index];
                        ThreadRow {
                            id: thread.id.clone(),
                            parent_id: thread.parent_thread_id.clone(),
                            depth: 0,
                            title: thread.title.clone(),
                            state: thread.state,
                            idle_seconds: thread.last_active_at.elapsed().map(|idle| idle.as_secs()).unwrap_or(0),
                            running_seconds: thread.running_for().map(|running| running.as_secs()),
                            turns: thread.turns,
                            unread: thread.is_unread() && self.selected_thread.as_deref() != Some(thread.id.as_str()),
                            pinned: thread.pinned,
                            group_id: thread.group_id.clone(),
                            provider: hub.pool.agent(thread.agent_index).spec.provider.clone(),
                            needs_approval: thread.pending_permission.is_some(),
                            model: if detailed { super::detailed_row::model_label(thread) } else { String::new() },
                            last_reply: if detailed { super::detailed_row::last_reply_line(thread) } else { String::new() },
                        }
                    })
                    .chain(self.terminal_threads.in_folder(&group.folder, search).into_iter().map(terminal_thread_row))
                    .collect(),
                group_list: hub.groups_for(&group.folder),
                grouped: Vec::new(),
                folder: group.folder,
                title: group.title,
            })
            .collect()
    }

    /// Up/Down open the previous/next thread in the list, Esc clears the search. Works while the search box has focus.
    pub(crate) fn sidebar_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let keystroke = &event.keystroke;
        if keystroke.modifiers.modified() {
            return;
        }
        match keystroke.key.as_str() {
            "up" | "down" => {
                let order = &self.visible_thread_order;
                let current = self.selected_thread.as_ref().and_then(|id| order.iter().position(|other| other == id));
                let next = match (keystroke.key.as_str(), current) {
                    (_, None) => 0,
                    ("up", Some(index)) => index.saturating_sub(1),
                    (_, Some(index)) => (index + 1).min(order.len().saturating_sub(1)),
                };
                if let Some(thread_id) = order.get(next).cloned() {
                    self.picked_threads.clear();
                    self.open_thread(thread_id, cx);
                }
                cx.stop_propagation();
            }
            "escape" if self.select_mode => {
                self.exit_select_mode(cx);
                cx.stop_propagation();
            }
            "escape" if self.sidebar_search_open => {
                self.close_sidebar_search(window, cx);
                cx.stop_propagation();
            }
            _ => {}
        }
    }

    pub(super) fn open_sidebar_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.sidebar_search_open = true;
        self.search.update(cx, |search, cx| search.focus(window, cx));
        cx.notify();
    }

    pub(super) fn close_sidebar_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.sidebar_search_open = false;
        self.search.update(cx, |search, cx| search.set_value("", window, cx));
        cx.notify();
    }
}

/// Sorts each project's threads into day groups (running first) and nests helpers under their parents.
fn group_threads(rows: &mut [ProjectRow]) {
    for project in rows.iter_mut() {
        project.threads.sort_by_key(|thread| if thread.running_seconds.is_some() { 0 } else { (thread.idle_seconds / 86400).min(2) + 1 });
        project.threads = nest_under_parents(std::mem::take(&mut project.threads));
    }
}
