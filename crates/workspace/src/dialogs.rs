//! Small text dialogs: rename a thread, edit a project's worker rules.

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::dialog::{DialogAction, DialogClose, DialogFooter};
use gpui_kit::component::input::{Input, InputState, Textarea, TextareaState};
use gpui_kit::component::{WindowExt as _, v_flex};
use gpui_kit::*;
use hub::{HubCall, ProjectCall};

use crate::settings_kit::CONTROL_HEIGHT;
use crate::{MiraiWindow, short_folder_name};

/// A 28 px dialog button; give it `.primary()` or `.danger()`.
pub(crate) fn dialog_button(id: &'static str, label: impl Into<SharedString>) -> Button {
    Button::new(id).label(label.into()).h(CONTROL_HEIGHT)
}

/// The quiet "Cancel" (or "Close") left of the main action.
pub(crate) fn quiet_button(id: &'static str, label: &'static str) -> Button {
    dialog_button(id, label).ghost()
}

/// The explaining text of a dialog.
pub(crate) fn body_text(text: impl Into<SharedString>, cx: &App) -> Div {
    div().text_size(ui::kit::tokens::text_ui(cx)).text_color(::theme::palette(cx).text_soft).child(text.into())
}

pub(crate) fn footer(ok_label: &'static str) -> DialogFooter {
    DialogFooter::new()
        .child(DialogClose::new().child(quiet_button("dialog-cancel", "Cancel")))
        .child(DialogAction::new().child(dialog_button("dialog-ok", ok_label).primary()))
}

impl MiraiWindow {
    pub(crate) fn rename_thread(&mut self, thread_id: String, window: &mut Window, cx: &mut Context<Self>) {
        let title = self.hub.read().thread(&thread_id).map(|thread| thread.title.clone()).unwrap_or_default();
        let input = cx.new(|cx| InputState::new(window, cx).default_value(title));
        let hub = self.hub.clone();
        agent::sounds::play(agent::sounds::Sound::DialogOpen);
        window.open_dialog(cx, move |dialog, _, _| {
            let input_for_ok = input.clone();
            let hub = hub.clone();
            let thread_id = thread_id.clone();
            dialog.title("Rename thread").child(Input::new(&input).h(CONTROL_HEIGHT)).footer(footer("Rename")).on_ok(move |_, _, cx| {
                agent::sounds::play(agent::sounds::Sound::Confirm);
                let title = input_for_ok.read(cx).value().to_string();
                hub.send(HubCall::ThreadRename { thread_id: thread_id.clone(), title });
                true
            })
        });
    }

    pub(crate) fn new_workspace_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let input = cx.new(|cx| InputState::new(window, cx).placeholder("Workspace name"));
        let hub = self.hub.clone();
        agent::sounds::play(agent::sounds::Sound::DialogOpen);
        window.open_dialog(cx, move |dialog, _, _| {
            let input_for_ok = input.clone();
            let hub = hub.clone();
            dialog.title("New workspace").child(Input::new(&input).h(CONTROL_HEIGHT)).footer(footer("Create")).on_ok(move |_, _, cx| {
                let name = input_for_ok.read(cx).value().trim().to_string();
                if name.is_empty() {
                    return false;
                }
                agent::sounds::play(agent::sounds::Sound::Confirm);
                hub.send(HubCall::Project(ProjectCall::Workspace { action: "create".into(), name: name.clone(), new_name: String::new(), folder: String::new() }));
                hub.send(HubCall::Project(ProjectCall::Workspace { action: "show".into(), name, new_name: String::new(), folder: String::new() }));
                true
            })
        });
    }

    pub(crate) fn edit_project_rules(&mut self, folder: String, window: &mut Window, cx: &mut Context<Self>) {
        crate::rules_view::open_rules_drawer_for(self, folder, false, window, cx);
    }

    /// One path per line, relative to the project folder. Attached to each new session's first turn.
    pub(crate) fn edit_pinned_files(&mut self, folder: String, window: &mut Window, cx: &mut Context<Self>) {
        let pinned = self.hub.read().pinned_files(&folder).join("\n");
        let editor = cx.new(|cx| TextareaState::new(window, cx).rows(8).placeholder("_Memory\\handoff.md\nCLAUDE.md").default_value(pinned));
        let hub = self.hub.clone();
        let title = format!("Pinned files · {}", short_folder_name(&folder));
        window.open_dialog(cx, move |dialog, _, cx| {
            let editor_for_ok = editor.clone();
            let hub = hub.clone();
            let folder = folder.clone();
            dialog
                .title(title.clone())
                .w(px(480.))
                .child(
                    v_flex()
                        .gap_2()
                        .child(body_text("One path per line, inside the project. Attached to the first message of each new session.", cx))
                        .child(Textarea::new(&editor)),
                )
                .footer(footer("Save"))
                .on_ok(move |_, _, cx| {
                    agent::sounds::play(agent::sounds::Sound::Confirm);
                    let files = editor_for_ok.read(cx).value().lines().map(String::from).collect();
                    hub.send(HubCall::Project(ProjectCall::SetPinned { folder: folder.clone(), files }));
                    true
                })
        });
    }
}
