use super::*;

impl MiraiWindow {
    pub(super) fn open_new_project(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let path = cx.new(|cx| InputState::new(window, cx).placeholder("F:\\work\\new-project"));
        let hub = self.hub.clone();
        let weak_view = cx.entity().downgrade();
        agent::sounds::play(agent::sounds::Sound::DialogOpen);
        window.open_dialog(cx, move |dialog, _, cx| {
            let path_for_ok = path.clone();
            let hub = hub.clone();
            let weak_view = weak_view.clone();
            dialog
                .title("New project")
                .w(px(560.))
                .child(
                    v_flex()
                        .gap_2()
                        .child(div().text_sm().child("Folder"))
                        .child(Input::new(&path))
                        .child(div().text_xs().text_color(cx.theme().muted_foreground).child("Full path. The folder is made if it does not exist yet (its parent must exist).")),
                )
                .footer(
                    DialogFooter::new()
                        .child(DialogClose::new().child(Button::new("new-project-cancel").label("Cancel").outline()))
                        .child(DialogAction::new().child(Button::new("new-project-ok").label("Create").primary())),
                )
                .on_ok(move |_, _, cx| {
                    let folder = path_for_ok.read(cx).value().trim().to_string();
                    if folder.is_empty() {
                        return false;
                    }
                    let hub = hub.clone();
                    let weak_view = weak_view.clone();
                    cx.spawn(async move |cx| {
                        let Ok(answer) = hub.call(HubCall::Project(ProjectCall::Create { folder: folder.clone() })).await else { return };
                        let created = answer.get("error").is_none();
                        let notice = match answer.get("error").and_then(Value::as_str) {
                            Some(error) => format!("could not create project: {error}"),
                            None => format!("project added: {folder}"),
                        };
                        hub.read().notice.replace(notice);
                        if created {
                            templates::offer_templates(&weak_view, folder, cx);
                        }
                    })
                    .detach();
                    true
                })
        });
    }

    pub(super) fn open_rename_project(&mut self, folder: String, name: String, window: &mut Window, cx: &mut Context<Self>) {
        let input = cx.new(|cx| InputState::new(window, cx).default_value(name));
        let hub = self.hub.clone();
        agent::sounds::play(agent::sounds::Sound::DialogOpen);
        window.open_dialog(cx, move |dialog, _, _| {
            let input_for_ok = input.clone();
            let hub = hub.clone();
            let folder = folder.clone();
            dialog
                .title("Rename project")
                .w(px(420.))
                .child(Input::new(&input))
                .footer(
                    DialogFooter::new()
                        .child(DialogClose::new().child(Button::new("rename-project-cancel").label("Cancel").outline()))
                        .child(DialogAction::new().child(Button::new("rename-project-ok").label("Rename").primary())),
                )
                .on_ok(move |_, _, cx| {
                    let name = input_for_ok.read(cx).value().trim().to_string();
                    if name.is_empty() {
                        return false;
                    }
                    agent::sounds::play(agent::sounds::Sound::Confirm);
                    hub.send(HubCall::Project(ProjectCall::Rename { folder: folder.clone(), name }));
                    true
                })
        });
    }

    pub(super) fn confirm_remove_project(&mut self, folder: String, window: &mut Window, cx: &mut Context<Self>) {
        let hub = self.hub.clone();
        agent::sounds::play(agent::sounds::Sound::DialogOpen);
        window.open_dialog(cx, move |dialog, _, cx| {
            let hub = hub.clone();
            let folder_for_ok = folder.clone();
            dialog
                .title("Remove project from Mirai?")
                .w(px(480.))
                .child(
                    v_flex()
                        .gap_2()
                        .child(div().text_sm().child(folder.clone()))
                        .child(div().text_xs().text_color(cx.theme().muted_foreground).child("Only the list entry goes. The folder, its files and its threads are kept.")),
                )
                .footer(
                    DialogFooter::new()
                        .child(DialogClose::new().child(Button::new("remove-project-cancel").label("Cancel").outline()))
                        .child(DialogAction::new().child(Button::new("remove-project-ok").label("Remove").danger())),
                )
                .on_ok(move |_, _, _| {
                    agent::sounds::play(agent::sounds::Sound::Deleted);
                    hub.send(HubCall::Project(ProjectCall::Remove { folder: folder_for_ok.clone() }));
                    true
                })
        });
    }
}
