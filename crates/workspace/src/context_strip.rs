//! The row on the message box's frame: the project and branch chips with their menus, and what changed.
//! Projects are switched only from the title bar menu.

use gpui_kit::component::menu::{DropdownMenu as _, PopupMenu, PopupMenuItem};
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::*;

use crate::MiraiWindow;
use crate::composer_kit;
use crate::keymap::OpenRecentProjects;

type StripAction = fn(&mut MiraiWindow, &mut Window, &mut Context<MiraiWindow>);

fn action_item(label: &'static str, view: &Entity<MiraiWindow>, action: StripAction) -> PopupMenuItem {
    let view = view.clone();
    PopupMenuItem::new(label).on_click(move |_, window, cx| view.update(cx, |this, cx| action(this, window, cx)))
}

fn branch_work_items(menu: PopupMenu, view: &Entity<MiraiWindow>) -> PopupMenu {
    menu.item(action_item("New worktree", view, |this, window, cx| this.ask_worktree_branch(window, cx)))
        .item(action_item("Start from GitHub issue…", view, |this, window, cx| this.open_issue_picker(window, cx)))
}

fn folder_items(menu: PopupMenu, view: &Entity<MiraiWindow>, linked_to_server: bool) -> PopupMenu {
    let menu = menu
        .item(action_item("Open recent project…", view, |this, window, cx| this.on_open_recent_projects(&OpenRecentProjects, window, cx)))
        .item(action_item("Open folder…", view, |this, _, cx| this.pick_project_folder(cx)))
        .separator()
        .item(action_item("Project rules", view, |this, window, cx| crate::rules_view::open_rules_drawer(this, window, cx)));
    if !linked_to_server {
        return menu;
    }
    menu.item(action_item("Deploy changes…", view, |this, window, cx| this.open_deploy_drawer(window, cx)))
}

impl MiraiWindow {
    pub(crate) fn render_context_strip(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let changed = self.git_panel.read(cx).changed_count();
        // A team leader's thread shows its team room on the strip.
        let team = self.selected_thread.as_deref().and_then(|thread_id| self.team_summary(thread_id)).map(|summary| self.render_team_strip_item(&summary, cx));
        composer_kit::context_row()
            .child(self.render_folder_chip(cx))
            .children(self.git_branch.clone().map(|branch| self.render_branch_chip(branch, cx)))
            .child(div().flex_1())
            .children((changed > 0).then(|| self.render_changed_note(changed, cx)))
            .children(team)
    }

    fn render_folder_chip(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let folder = self.project_root.clone();
        let name = self.hub.read().project_for_folder(&folder).map(|(_, name)| name).unwrap_or_else(|| crate::short_folder_name(&folder));
        let view = cx.entity();
        let has_branch = self.git_branch.is_some();
        composer_kit::context_chip("strip-folder", "folder", name, true, cx).min_w_0().tooltip(folder.clone()).dropdown_menu_with_anchor(Anchor::BottomLeft, move |menu, _, _| {
            agent::sounds::play(agent::sounds::Sound::MenuOpen);
            let linked_to_server = crate::editor_header::is_linked_to_server(std::path::Path::new(&folder));
            let mut menu = folder_items(menu, &view, linked_to_server);
            // Without a repository there is no branch chip to hold these.
            if !has_branch {
                menu = branch_work_items(menu, &view);
            }
            ui::picker_menu(menu)
        })
    }

    fn render_branch_chip(&self, branch: String, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let view = cx.entity();
        composer_kit::context_chip("strip-branch", "branch", branch, true, cx).min_w_0().tooltip("Git changes, worktree and issues").dropdown_menu_with_anchor(Anchor::BottomLeft, move |menu, _, _| {
            agent::sounds::play(agent::sounds::Sound::MenuOpen);
            let menu = menu
                .item(action_item("Git changes", &view, |this, _, cx| this.show_git_panel(cx)))
                .item(action_item("Review and commit changes", &view, |this, window, cx| this.open_commit_drawer(window, cx)))
                .separator();
            ui::picker_menu(branch_work_items(menu, &view))
        })
    }

    fn render_changed_note(&self, changed: usize, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let text = if changed == 1 { "1 file changed".to_string() } else { format!("{changed} files changed") };
        composer_kit::context_note(text, cx)
            .id("strip-commit")
            .cursor_pointer()
            .tooltip(|window, cx| Tooltip::new("Review and commit changes").build(window, cx))
            .on_click(cx.listener(|this, _, window, cx| this.open_commit_drawer(window, cx)))
    }
}
