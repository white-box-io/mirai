//! "New worktree" from the context strip: ask for a branch name, run `git worktree add` off the UI thread,
//! add the new folder as a project and open a thread in it.

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::dialog::{DialogAction, DialogClose, DialogFooter};
use gpui_kit::component::input::{Input, InputState};
use gpui_kit::component::{WindowExt as _, v_flex};
use gpui_kit::*;
use hub::{HubCall, ProjectCall};
use std::path::PathBuf;

use crate::{MiraiWindow, NoticeExt as _};

fn default_branch_name() -> String {
    let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|elapsed| elapsed.as_nanos()).unwrap_or_default();
    format!("mirai/{:06x}", nanos & 0xff_ffff)
}

impl MiraiWindow {
    pub(crate) fn ask_worktree_branch(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let input = cx.new(|cx| InputState::new(window, cx).default_value(default_branch_name()));
        let view = cx.entity().downgrade();
        window.open_dialog(cx, move |dialog, _, _| {
            let input_for_ok = input.clone();
            let view = view.clone();
            let footer = DialogFooter::new()
                .child(DialogClose::new().child(Button::new("worktree-cancel").label("Cancel").outline()))
                .child(DialogAction::new().child(Button::new("worktree-ok").label("Create worktree").primary()));
            dialog.title("New worktree").child(v_flex().gap_2().child(Input::new(&input))).footer(footer).on_ok(move |_, _, cx| {
                let branch = input_for_ok.read(cx).value().trim().to_string();
                if branch.is_empty() {
                    return false;
                }
                let _ = view.update(cx, |this, cx| this.create_worktree(branch, cx));
                true
            })
        });
    }

    fn create_worktree(&mut self, branch: String, cx: &mut Context<Self>) {
        let project = PathBuf::from(&self.project_root);
        self.hub.read_notice(format!("Creating worktree {branch}..."));
        cx.notify();
        cx.spawn(async move |this, cx| {
            let branch_for_git = branch.clone();
            let result = cx.background_executor().spawn(async move { git_panel::add_worktree(&project, &branch_for_git) }).await;
            let _ = this.update(cx, |this, cx| match result {
                Ok(folder) => {
                    let folder = hub::windows_folder(&folder.to_string_lossy());
                    this.hub.send(HubCall::Project(ProjectCall::Create { folder: folder.clone() }));
                    this.hub.read_notice(format!("Worktree ready on {branch}"));
                    this.set_active_project(folder, cx);
                }
                Err(message) => {
                    this.hub.read_notice(format!("Worktree failed: {message}"));
                    cx.notify();
                }
            });
        })
        .detach();
    }
}
