//! Ctrl+Alt+R: pick one of the recently opened project folders (all workspaces) and switch to it.

use gpui_kit::component::command::{Command, CommandItem, CommandState};
use gpui_kit::component::{ActiveTheme as _, Sizable as _, WindowExt as _, h_flex};
use gpui_kit::*;
use hub::{HubCall, ProjectCall};

use crate::MiraiWindow;
use crate::keymap::OpenRecentProjects;

/// (folder, project name) of each recent folder, newest first. Folders are not probed on disk: that blocks on slow drives.
fn recent_projects(hub: &hub::HubHandle) -> Vec<(String, String)> {
    let hub = hub.read();
    hub.recent_folders
        .iter()
        .map(|folder| {
            let name = hub.project_for_folder(folder).map(|(_, name)| name).unwrap_or_else(|| agent::projects::short_folder_name(folder));
            (folder.clone(), name)
        })
        .collect()
}

fn project_row(name: String, folder: String, current: bool, cx: &App) -> impl IntoElement + use<> {
    let theme = cx.theme();
    h_flex()
        .flex_1()
        .min_w_0()
        .gap_2()
        .items_center()
        .child(ui::mirai_icon("folder").small().text_color(if current { theme.primary } else { theme.muted_foreground }))
        .child(div().flex_none().child(name))
        .child(div().flex_1().min_w_0().truncate().text_xs().opacity(0.7).child(folder))
}

impl MiraiWindow {
    pub(crate) fn on_open_recent_projects(&mut self, _: &OpenRecentProjects, window: &mut Window, cx: &mut Context<Self>) {
        let projects = recent_projects(&self.hub);
        let current = self.hub.read().working_folder.clone();
        let hub = self.hub.clone();
        let palette = cx.new(|cx| CommandState::new(window, cx));
        let focus_palette = palette.clone();
        window.defer(cx, move |window, cx| focus_palette.read(cx).focus_handle(cx).focus(window, cx));
        window.open_dialog(cx, move |dialog, _, _| {
            let (palette, projects, current, hub) = (palette.clone(), projects.clone(), current.clone(), hub.clone());
            dialog.close_button(false).p_0().content(move |content, _, cx| {
                let items = projects.iter().map(|(folder, name)| {
                    let (row_name, row_folder, is_current) = (name.clone(), folder.clone(), agent::projects::same_folder(folder, &current));
                    CommandItem::new().label(name.clone()).keywords([folder.clone()]).child(move |_, cx| project_row(row_name.clone(), row_folder.clone(), is_current, cx))
                });
                let folders: Vec<String> = projects.iter().map(|(folder, _)| folder.clone()).collect();
                let hub = hub.clone();
                content.child(
                    Command::new(&palette)
                        .bordered(false)
                        .rounded(cx.theme().radius_lg)
                        .placeholder("Open recent project…")
                        .max_h(px(360.))
                        .items(items)
                        .empty(|_, _, cx| ui::muted_row("No recent projects", cx))
                        .on_confirm(move |index, window, cx| {
                            window.close_dialog(cx);
                            if let Some(folder) = folders.get(index.row) {
                                hub.send(HubCall::Project(ProjectCall::Select { folder: folder.clone() }));
                            }
                        }),
                )
            })
        });
    }
}
