use super::*;

fn workspace_call(action: &str, name: &str) -> HubCall {
    HubCall::Project(ProjectCall::Workspace { action: action.into(), name: name.into(), new_name: String::new(), folder: String::new() })
}

fn build_workspace_menu(
    menu: gpui_kit::component::menu::PopupMenu,
    workspaces: &[String],
    current: &str,
    view: &Entity<MiraiWindow>,
) -> gpui_kit::component::menu::PopupMenu {
    let mut menu = menu;
    for name in workspaces {
        let (switch_view, name_to_show) = (view.clone(), name.clone());
        menu = menu.item(PopupMenuItem::new(name.clone()).checked(current == name.as_str()).on_click(move |_, _, cx| switch_view.update(cx, |this, cx| this.switch_workspace(name_to_show.clone(), cx))));
    }
    let all_view = view.clone();
    let (new_view, manage_view, add_view, settings_view) = (view.clone(), view.clone(), view.clone(), view.clone());
    menu.item(PopupMenuItem::new("All workspaces").checked(current.is_empty()).on_click(move |_, _, cx| all_view.update(cx, |this, cx| this.switch_workspace("all".to_string(), cx))))
        .separator()
        .item(PopupMenuItem::new("New workspace…").on_click(move |_, window, cx| new_view.update(cx, |this, cx| this.new_workspace_dialog(window, cx))))
        .item(PopupMenuItem::new("Manage workspaces…").on_click(move |_, _, cx| manage_view.update(cx, |this, cx| this.open_settings(crate::SettingsTab::Workspaces, cx))))
        .item(PopupMenuItem::new("Add project folder").on_click(move |_, _, cx| add_view.update(cx, |this, cx| this.pick_project_folder(cx))))
        .item(PopupMenuItem::new("Settings").on_click(move |_, _, cx| settings_view.update(cx, |this, cx| this.open_settings(crate::SettingsTab::Look, cx))))
}

impl MiraiWindow {
    /// Show another workspace; when the open project is not in it, its most recent project opens.
    pub(crate) fn switch_workspace(&mut self, name: String, cx: &mut Context<Self>) {
        let hub = self.hub.clone();
        let open_folder = self.project_root.clone();
        cx.spawn(async move |this, cx| {
            let _ = hub.call(workspace_call("show", &name)).await;
            let next_folder = {
                let hub = hub.read();
                if hub.in_shown_workspace(&open_folder) { None } else { hub.project_groups("").first().map(|group| group.folder.clone()) }
            };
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

    pub(super) fn render_workspace_switcher(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let (workspaces, current) = {
            let hub = self.hub.read();
            (hub.workspaces.clone(), hub.workspace.clone())
        };
        let label = if current.is_empty() { "All workspaces".to_string() } else { current.clone() };
        let view = cx.entity();
        ui::kit::shell::sidebar_chrome::workspace_switcher_button(label)
            .dropdown_menu(move |menu, _, _| ui::picker_menu(build_workspace_menu(menu, &workspaces, &current, &view)))
    }
}
