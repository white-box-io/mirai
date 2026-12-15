use super::*;
use ui::kit::shell::sidebar_chrome::{project_running_badge, project_switcher_button, project_switcher_content};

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

fn thread_count_label(count: usize) -> String {
    if count == 1 { "1 thread".to_string() } else { format!("{count} threads") }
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
        let remembered = self.remembered_thread(&folder);
        let newest_thread = remembered.or_else(|| {
            let hub = hub.read();
            hub.project_groups("")
                .into_iter()
                .find(|group| agent::projects::same_folder(&group.folder, &folder))
                .and_then(|group| group.threads.first().map(|&thread_index| hub.threads[thread_index].id.clone()))
        });
        cx.spawn(async move |this, cx| {
            let _ = hub.call(HubCall::Project(ProjectCall::Select { folder })).await;
            this.update(cx, |this, cx| {
                match newest_thread {
                    Some(thread_id) => this.open_thread(thread_id, cx),
                    None => this.selected_thread = None,
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub(super) fn render_project_switcher(&self, layout: &SidebarLayout, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme().clone();
        let current = layout.switcher_projects.iter().find(|project| project.is_working_folder);
        let title = current.map(|project| project.title.clone()).unwrap_or_else(|| agent::projects::short_folder_name(&self.project_root));
        let thread_count = current.map(|project| project.thread_count).unwrap_or(0);
        let running_elsewhere: usize = layout.switcher_projects.iter().filter(|project| !project.is_working_folder).map(|project| project.running).sum();
        let workspace = self.hub.read().workspace.clone();
        let workspace_label = if workspace.is_empty() { "All workspaces".to_string() } else { workspace };
        let (projects, view) = (layout.switcher_projects.clone(), cx.entity());
        let running_badge = (running_elsewhere > 0).then(|| {
            let spinner = running_spinner("project-switcher", theme.primary, cx);
            project_running_badge(running_elsewhere, spinner, &theme, cx)
        });
        let content = project_switcher_content(title, thread_count_label(thread_count), running_badge, &theme, cx);
        project_switcher_button(content, move |menu, _, _| ui::picker_menu(build_project_menu(menu, &projects, workspace_label.clone(), &view)))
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

    /// The project name in the title bar: a menu of every project with what runs and what needs you there.
    /// Picking one swaps the whole window to it (threads, chat tabs, files, explorer), with no new window.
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
                let recent_view = view.clone();
                let menu = build_project_menu(menu, &projects, workspace_label.clone(), &view).item(
                    PopupMenuItem::new("Open recent…").on_click(move |_, window, cx| {
                        recent_view.update(cx, |this, cx| this.on_open_recent_projects(&crate::keymap::OpenRecentProjects, window, cx))
                    }),
                );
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
