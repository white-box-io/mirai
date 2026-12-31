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
        for link in paths::open_uri::take() {
            self.open_app_link(link, cx);
        }
    }

    /// A `mirai://<extension>/…` link (an extension's sign-in coming back from the browser) goes to the extension
    /// host whose extension registered a link handler for it, else to the shared host, which activates the extension.
    /// While the shared host is still starting the link waits for the next hub change.
    fn open_app_link(&mut self, link: String, cx: &mut Context<Self>) {
        let hosts = self.all_ext_hosts();
        let target = hosts.iter().find(|host| host.read(cx).takes_link(&link)).or(hosts.first());
        let Some(target) = target else { return };
        if target.read(cx).hand_app_link(&link) {
            return;
        }
        if target.read(cx).status == ext_host_ui::HostStatus::Starting {
            paths::open_uri::push(link);
        } else {
            eprintln!("[extensions] a mirai:// link came while extensions were not running");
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
