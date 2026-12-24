use super::*;

pub(super) const SIDEBAR_THREAD_INDENT: Pixels = px(38.);

pub(super) use ui::kit::shell::sidebar_chrome::section_title;

/// "now", "3m", "2h", "5d" from seconds ago.
pub(crate) fn relative_time(seconds_ago: u64) -> String {
    match seconds_ago {
        0..=59 => "now".into(),
        60..=3599 => format!("{}m", seconds_ago / 60),
        3600..=86399 => format!("{}h", seconds_ago / 3600),
        _ => format!("{}d", seconds_ago / 86400),
    }
}

/// Ids from `anchor` to `clicked` in the sidebar's order, both included.
pub(super) fn thread_range(order: &[String], anchor: &str, clicked: &str) -> Vec<String> {
    let position = |wanted: &str| order.iter().position(|id| id == wanted);
    match (position(anchor), position(clicked)) {
        (Some(first), Some(second)) => order[first.min(second)..=first.max(second)].to_vec(),
        _ => vec![clicked.to_string()],
    }
}

pub(super) fn thread_menu(menu: gpui_kit::component::menu::PopupMenu, view: &Entity<MiraiWindow>, clicked: &str, cx: &App) -> gpui_kit::component::menu::PopupMenu {
    agent::sounds::play(agent::sounds::Sound::MenuOpen);
    let thread_ids = view.read(cx).threads_for_menu(clicked);
    let count = thread_ids.len();
    let (archive_view, delete_view, open_view, rename_view) = (view.clone(), view.clone(), view.clone(), view.clone());
    let (archive_ids, delete_ids) = (thread_ids.clone(), thread_ids);
    let clicked = clicked.to_string();
    let rename_id = clicked.clone();
    let pin_id = clicked.clone();
    let pin_view = view.clone();
    let is_pinned = view.read(cx).hub.read().thread(&clicked).is_some_and(|thread| thread.pinned);
    let copy_id = clicked.clone();
    let copy_title = view.read(cx).hub.read().thread(&clicked).map(|thread| thread.title.clone()).unwrap_or_default();
    let can_continue = count == 1 && view.read(cx).has_session_file(&clicked);
    let (continue_view, continue_id) = (view.clone(), clicked.clone());
    let (select_view, select_id) = (view.clone(), clicked.clone());
    let select_id_for_groups = clicked.clone();
    let mut menu = menu;
    if count == 1 {
        menu = menu
            .item(PopupMenuItem::new("Select").on_click(move |_, _, cx| select_view.update(cx, |this, cx| this.enter_select_mode(Some(select_id.clone()), cx))))
            .item(PopupMenuItem::new("Open").on_click(move |_, _, cx| open_view.update(cx, |this, cx| this.open_thread(clicked.clone(), cx))))
            .item(PopupMenuItem::new("Copy title").on_click(move |_, _, cx| cx.write_to_clipboard(ClipboardItem::new_string(copy_title.clone()))))
            .item(PopupMenuItem::new("Copy thread ID").on_click(move |_, _, cx| cx.write_to_clipboard(ClipboardItem::new_string(copy_id.clone()))))
            .item(PopupMenuItem::new(if is_pinned { "Unpin" } else { "Pin" }).on_click(move |_, _, cx| pin_view.update(cx, |this, cx| this.toggle_pinned_thread(&pin_id, cx))))
            .item(PopupMenuItem::new("Rename…").on_click(move |_, window, cx| rename_view.update(cx, |this, cx| this.rename_thread(rename_id.clone(), window, cx))));
        if can_continue {
            menu = menu.item(PopupMenuItem::new("Continue in new thread").on_click(move |_, _, cx| continue_view.update(cx, |this, cx| this.continue_in_new_thread(continue_id.clone(), cx))));
        }
        menu = super::groups::thread_group_items(menu.separator(), view, &select_id_for_groups, cx);
    }
    let suffix = if count == 1 { String::new() } else { format!(" {count} threads") };
    menu.item(PopupMenuItem::new(format!("Archive{suffix}")).on_click(move |_, _, cx| archive_view.update(cx, |this, cx| this.archive_threads(archive_ids.clone(), cx))))
        .item(PopupMenuItem::new(format!("Delete{suffix}…")).on_click(move |_, window, cx| delete_view.update(cx, |this, cx| this.confirm_delete_threads(delete_ids.clone(), window, cx))))
}

#[cfg(test)]
mod thread_pick_tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn shift_range_works_both_ways() {
        let order: Vec<String> = ["a", "b", "c", "d"].iter().map(|id| id.to_string()).collect();
        assert_eq!(thread_range(&order, "b", "d"), ["b", "c", "d"]);
        assert_eq!(thread_range(&order, "d", "b"), ["b", "c", "d"]);
        assert_eq!(thread_range(&order, "x", "c"), ["c"]);
    }
}

/// Project ⋯ → Git checkpoints: on/off, or set git up first when the folder has no repository.
pub(super) fn git_checkpoints_item(folder: &str, view: &Entity<MiraiWindow>) -> PopupMenuItem {
    let folder = folder.to_string();
    let view = view.clone();
    let has_repo = office::git_checkpoints::repo_root(std::path::Path::new(&folder)).is_some();
    if !has_repo {
        return PopupMenuItem::new("Set up git checkpoints…").on_click(move |_, _, cx| view.update(cx, |this, cx| this.set_up_git_checkpoints(folder.clone(), cx)));
    }
    let on = office::git_checkpoints::is_on(&folder);
    PopupMenuItem::new("Git checkpoints").checked(on).on_click(move |_, _, cx| {
        let message = match office::git_checkpoints::set_on(&folder, !on) {
            Ok(()) if on => "Git checkpoints off for this project".to_string(),
            Ok(()) => "Git checkpoints on: a commit before and after each worker turn, and one per pull or upload".to_string(),
            Err(error) => format!("could not change git checkpoints: {error:#}"),
        };
        view.update(cx, |this, cx| {
            this.hub.read().notice.replace(message);
            cx.notify();
        });
    })
}

pub(super) fn project_menu(
    menu: gpui_kit::component::menu::PopupMenu,
    folder: &str,
    hub: &hub::HubHandle,
    view: &Entity<MiraiWindow>,
    _: &mut App,
) -> gpui_kit::component::menu::PopupMenu {
    let (workspaces, current_workspace) = {
        let hub = hub.read();
        (hub.workspaces.clone(), hub.workspace_of(folder))
    };
    let send = |call: fn(String) -> ProjectCall| {
        let hub = hub.clone();
        let folder = folder.to_string();
        move |_: &ClickEvent, _: &mut Window, _: &mut App| hub.send(HubCall::Project(call(folder.clone())))
    };
    let mut menu = menu
        .item(PopupMenuItem::new("New threads open here").on_click(send(|folder| ProjectCall::Select { folder })))
        .item(PopupMenuItem::new("Open in Zed").on_click({
            let folder = folder.to_string();
            let hub = hub.clone();
            move |_, _, _| {
                if let Err(error) = zed_bridge::open_in_zed(&folder) {
                    hub.read().notice.replace(format!("could not open Zed: {error}"));
                }
            }
        }))
        .item(PopupMenuItem::new("Worker rules…").on_click({
            let view = view.clone();
            let folder = folder.to_string();
            move |_, window, cx| view.update(cx, |this, cx| this.edit_project_rules(folder.clone(), window, cx))
        }))
        .item(PopupMenuItem::new("Memory…").on_click({
            let view = view.clone();
            let folder = folder.to_string();
            move |_, window, cx| view.update(cx, |this, cx| this.open_memory_sheet(folder.clone(), window, cx))
        }))
        .item(PopupMenuItem::new("MCP servers…").on_click({
            let view = view.clone();
            let folder = folder.to_string();
            move |_, window, cx| view.update(cx, |this, cx| this.open_project_mcp_sheet(folder.clone(), window, cx))
        }))
        .item(git_checkpoints_item(folder, view))
        .item(PopupMenuItem::new("Pinned files…").on_click({
            let view = view.clone();
            let folder = folder.to_string();
            move |_, window, cx| view.update(cx, |this, cx| this.edit_pinned_files(folder.clone(), window, cx))
        }))
        .item(PopupMenuItem::new("New thread group…").on_click({
            let view = view.clone();
            let folder = folder.to_string();
            move |_, window, cx| view.update(cx, |this, cx| this.new_group_dialog(folder.clone(), None, window, cx))
        }))
        .separator()
        .label("Workspace");
    for name in workspaces.iter().cloned() {
        let hub = hub.clone();
        let folder = folder.to_string();
        let checked = current_workspace.as_deref() == Some(name.as_str());
        menu = menu.item(PopupMenuItem::new(name.clone()).checked(checked).on_click(move |_, _, _| {
            hub.send(HubCall::Project(ProjectCall::Workspace { action: "assign".into(), name: name.clone(), new_name: String::new(), folder: folder.clone() }))
        }));
    }
    let hub_for_none = hub.clone();
    let folder_for_none = folder.to_string();
    let menu = menu
        .item(PopupMenuItem::new("No workspace").checked(current_workspace.is_none()).on_click(move |_, _, _| {
            hub_for_none.send(HubCall::Project(ProjectCall::Workspace {
                action: "assign".into(),
                name: String::new(),
                new_name: String::new(),
                folder: folder_for_none.clone(),
            }))
        }))
        .separator()
        .item(PopupMenuItem::new("Archive project").on_click(send(|folder| ProjectCall::Archive { folder, archived: true })))
        .item(PopupMenuItem::new("Remove from list").on_click(send(|folder| ProjectCall::Remove { folder })));
    ui::picker_menu(menu)
}
