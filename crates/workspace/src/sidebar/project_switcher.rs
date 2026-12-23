use super::*;

pub(super) fn switcher_project(project: &ProjectRow) -> SwitcherProject {
    SwitcherProject {
        folder: project.folder.clone(),
        title: project.title.clone(),
        thread_count: project.threads.len(),
        running: project.threads.iter().filter(|thread| thread.state == ThreadState::Running).count(),
        needs_you: project.threads.iter().filter(|thread| thread.needs_approval).count(),
        is_working_folder: project.is_working_folder,
    }
}

/// (text, is_attention) shown at the right of a project in the menu.
fn project_status_label(project: &SwitcherProject) -> (String, bool) {
    if project.needs_you > 0 {
        ("Needs you".to_string(), true)
    } else if project.running > 0 {
        (format!("{} running", project.running), true)
    } else {
        (project.thread_count.to_string(), false)
    }
}

fn project_menu_item(project: &SwitcherProject, view: &Entity<MiraiWindow>) -> PopupMenuItem {
    let (status, attention) = project_status_label(project);
    let title = project.title.clone();
    let folder = project.folder.clone();
    let view = view.clone();
    PopupMenuItem::element(move |_, cx| {
        let theme = cx.theme();
        let status_color = if attention { theme.primary } else { theme.muted_foreground };
        h_flex()
            .w_full()
            .gap_3()
            .child(div().flex_1().min_w_0().truncate().child(title.clone()))
            .child(div().flex_none().text_size(synara::ui_xs_size(cx)).text_color(status_color).child(status.clone()))
    })
    .search_text(project.title.clone())
    .checked(project.is_working_folder)
    .on_click(move |_, _, cx| view.update(cx, |this, cx| this.focus_project(folder.clone(), cx)))
}

fn build_project_menu(
    menu: gpui_kit::component::menu::PopupMenu,
    projects: &[SwitcherProject],
    workspace_label: String,
    view: &Entity<MiraiWindow>,
) -> gpui_kit::component::menu::PopupMenu {
    let mut menu = menu.label(format!("{workspace_label} · {} projects", projects.len()));
    for project in projects {
        menu = menu.item(project_menu_item(project, view));
    }
    let add_view = view.clone();
    menu.separator().item(PopupMenuItem::new("Add project…").on_click(move |_, _, cx| add_view.update(cx, |this, cx| this.pick_project_folder(cx))))
}

impl MiraiWindow {
    /// Switch the whole window to a project without starting a thread: the thread open there last opens,
    /// else its newest thread, if it has one.
    pub(crate) fn focus_project(&mut self, folder: String, cx: &mut Context<Self>) {
        let hub = self.hub.clone();
        let newest_thread = {
            let hub_state = self.hub.read();
            self.remembered_thread_in(&hub_state, &folder).or_else(|| {
                hub_state
                    .project_groups("")
                    .into_iter()
                    .find(|group| agent::projects::same_folder(&group.folder, &folder))
                    .and_then(|group| group.threads.first().map(|&thread_index| hub_state.threads[thread_index].id.clone()))
            })
        };
        match newest_thread {
            Some(thread_id) => {
                self.open_thread(thread_id, cx);
                self.return_to_dock_ext();
            }
            None => {
                self.selected_thread = None;
                cx.notify();
            }
        }
        cx.spawn(async move |_, _| {
            let _ = hub.call(HubCall::Project(ProjectCall::Select { folder })).await;
        })
        .detach();
    }
}

impl MiraiWindow {
    /// The projects for the title bar switcher, read when it opens.
    fn title_switcher_projects(&self) -> Vec<SwitcherProject> {
        let mut rows = self.sidebar_rows("");
        if self.sort_projects_by_name {
            rows.sort_by_key(|project| project.title.to_lowercase());
        }
        rows.iter().map(switcher_project).collect()
    }

    /// Threads that wait on the user in projects other than the open one.
    fn needs_you_elsewhere(&self) -> usize {
        let root = crate::project_focus::normalize_folder(&self.project_root);
        let hub = self.hub.read();
        hub.threads
            .iter()
            .filter(|thread| !thread.archived && thread.pending_permission.is_some() && crate::project_focus::normalize_folder(&thread.cwd) != root)
            .count()
    }

    /// The project name in the title bar: a menu of every project with what runs and what needs you there,
    /// then the workspaces. This is the one place to switch either one.
    /// Picking a project swaps the whole window to it (threads, chat tabs, files, explorer), with no new window.
    pub(crate) fn render_title_project_switcher(&self, project_name: String, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let view = cx.entity();
        let workspace = self.hub.read().workspace.clone();
        let workspace_label = if workspace.is_empty() { "All workspaces".to_string() } else { workspace };
        let waiting = self.needs_you_elsewhere();
        let warning = cx.theme().warning;
        let button = ui::kit::shell::title_bar::title_text_button("title-project", project_name)
            .tooltip(format!("{}  ·  Switch project (Ctrl+Alt+R)", self.project_root))
            .dropdown_menu(move |menu, _, cx| {
                let projects = view.read(cx).title_switcher_projects();
                let (workspaces, current_workspace) = {
                    let hub = view.read(cx).hub.read();
                    (hub.workspaces.clone(), hub.workspace.clone())
                };
                let recent_view = view.clone();
                let menu = build_project_menu(menu, &projects, workspace_label.clone(), &view).item(
                    PopupMenuItem::new("Open recent…").on_click(move |_, window, cx| {
                        recent_view.update(cx, |this, cx| this.on_open_recent_projects(&crate::keymap::OpenRecentProjects, window, cx))
                    }),
                );
                let menu = super::workspace_switcher::add_workspace_items(menu, &workspaces, &current_workspace, &view);
                ui::picker_menu(menu)
            });
        h_flex().items_center().gap_1().child(button).when(waiting > 0, |row| {
            row.child(
                div()
                    .px_1p5()
                    .rounded_full()
                    .text_size(synara::ui_xs_size(cx))
                    .text_color(warning)
                    .border_1()
                    .border_color(warning.opacity(0.5))
                    .child(if waiting == 1 { "1 needs you elsewhere".to_string() } else { format!("{waiting} need you elsewhere") }),
            )
        })
    }
}
