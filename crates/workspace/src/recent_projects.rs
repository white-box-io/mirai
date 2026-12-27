//! Ctrl+Alt+R: pick one of the recently opened project folders (all workspaces) and switch to it.

use gpui_kit::component::command::{Command, CommandItem, CommandState};
use gpui_kit::component::{ActiveTheme as _, WindowExt as _};
use gpui_kit::*;
use hub::{HubCall, ProjectCall};

use crate::MiraiWindow;
use crate::file_finder::{note_line, picker_command, picker_row, row_detail, row_icon};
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
    let icon = row_icon("folder", cx);
    picker_row(cx)
        .child(if current { icon.text_color(cx.theme().primary) } else { icon })
        .child(div().flex_none().child(name))
        .child(row_detail(folder, cx))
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
                    picker_command(Command::new(&palette))
                        .placeholder("Open recent project…")
                        .items(items)
                        .empty(|_, _, cx| note_line("No recent projects", cx))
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
