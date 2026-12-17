//! `mirai .` / `mirai <folder or file>`: a folder becomes the active project (added first when new), a file
//! opens in the editor. The paths wait in `paths::open_request`; the window takes them when it opens and each
//! time the hub changes (a second `mirai <path>` wakes it through mirai-mcp's `/open`).

use crate::MiraiWindow;
use gpui_kit::*;
use hub::{HubCall, ProjectCall};

impl MiraiWindow {
    pub(crate) fn open_command_line_paths(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        for path in paths::open_request::take() {
            if path.is_dir() {
                self.open_command_line_folder(path.to_string_lossy().into_owned(), cx);
            } else if path.is_file() {
                self.open_file(path, window, cx);
            }
        }
    }

    fn open_command_line_folder(&mut self, folder: String, cx: &mut Context<Self>) {
        let hub = self.hub.clone();
        cx.spawn(async move |this, cx| {
            let created = hub.call(HubCall::Project(ProjectCall::Create { folder: folder.clone() })).await;
            let failure = match created {
                Ok(answer) => answer.get("error").and_then(serde_json::Value::as_str).map(String::from),
                Err(error) => Some(format!("{error:#}")),
            };
            if let Some(failure) = failure {
                hub.read().notice.replace(format!("Could not open {folder}: {failure}"));
                this.update(cx, |_, cx| cx.notify()).ok();
                return;
            }
            this.update(cx, |this, cx| this.set_active_project(folder, cx)).ok();
        })
        .detach();
    }
}
