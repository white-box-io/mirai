use super::*;

fn workspace_call(action: &str, name: &str) -> HubCall {
    HubCall::Project(ProjectCall::Workspace { action: action.into(), name: name.into(), new_name: String::new(), folder: String::new() })
}

/// The workspace part of the title bar's project menu: every workspace, then new and manage.
pub(super) fn add_workspace_items(
    menu: gpui_kit::component::menu::PopupMenu,
    workspaces: &[String],
    current: &str,
    view: &Entity<MiraiWindow>,
) -> gpui_kit::component::menu::PopupMenu {
    let mut menu = menu.separator().label("Workspaces");
    for name in workspaces {
        let (switch_view, name_to_show) = (view.clone(), name.clone());
        menu = menu.item(PopupMenuItem::new(name.clone()).checked(current == name.as_str()).on_click(move |_, _, cx| switch_view.update(cx, |this, cx| this.switch_workspace(name_to_show.clone(), cx))));
    }
    let all_view = view.clone();
    let (new_view, manage_view) = (view.clone(), view.clone());
    menu.item(PopupMenuItem::new("All workspaces").checked(current.is_empty()).on_click(move |_, _, cx| all_view.update(cx, |this, cx| this.switch_workspace("all".to_string(), cx))))
        .item(PopupMenuItem::new("New workspace…").on_click(move |_, window, cx| new_view.update(cx, |this, cx| this.new_workspace_dialog(window, cx))))
        .item(PopupMenuItem::new("Manage workspaces…").on_click(move |_, _, cx| manage_view.update(cx, |this, cx| this.open_settings(crate::SettingsTab::Workspaces, cx))))
}

impl MiraiWindow {
    /// Show another workspace. When the open project is not in it, the whole window switches to the project
    /// open there last, else its most recent project, the same as picking that project in the switcher.
    pub(crate) fn switch_workspace(&mut self, name: String, cx: &mut Context<Self>) {
        let hub = self.hub.clone();
        let open_folder = self.project_root.clone();
        let shown_workspace = if name == "all" { String::new() } else { name.clone() };
        let leaving = self.hub.read().workspace.clone();
        if !leaving.is_empty() && !open_folder.is_empty() {
            self.project_focus.last_project_in_workspace.insert(leaving, open_folder.clone());
        }
        let remembered = self.project_focus.last_project_in_workspace.get(&name).cloned();
        let next_folder = {
            let mut hub_state = self.hub.read();
            hub_state.workspace = shown_workspace;
            hub_state.refresh_revision();
            if hub_state.in_shown_workspace(&open_folder) {
                None
            } else {
                remembered
                    .filter(|folder| hub_state.in_shown_workspace(folder))
                    .or_else(|| hub_state.project_groups("").first().map(|group| group.folder.clone()))
            }
        };
        cx.notify();
        cx.spawn(async move |this, cx| {
            let _ = hub.call(workspace_call("show", &name)).await;
            this.update(cx, |this, cx| {
                if let Some(folder) = next_folder {
                    this.focus_project(folder, cx);
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }
}
