//! What Dev MCP's ui_state reports: the window's state as plain JSON. Registered once; read only while Dev MCP is on.

use gpui_kit::component::WindowExt as _;
use gpui_kit::*;
use serde_json::{Value, json};

use crate::file_tabs::page_label;
use crate::MiraiWindow;

const NOTICES_REPORTED: usize = 5;

pub(crate) fn register(view: &Entity<MiraiWindow>) {
    let weak = view.downgrade();
    ui_probe::set_state_provider(move |window, cx| {
        let Some(view) = weak.upgrade() else { return Value::Null };
        let has_dialog = window.has_active_dialog(cx);
        let has_sheet = window.has_active_sheet(cx);
        let mut state = view.read(cx).describe_state(cx);
        state["dialog_open"] = json!(has_dialog);
        state["sheet_open"] = json!(has_sheet);
        state
    });
}

impl MiraiWindow {
    fn describe_state(&self, cx: &App) -> Value {
        let pane = self.editor_pane.read(cx);
        let open_files: Vec<String> = pane.files().iter().map(|file| file.path().to_string_lossy().into_owned()).collect();
        json!({
            "page": page_label(self.page),
            "selected_thread": self.selected_thread,
            "project_root": self.project_root,
            "git_branch": self.git_branch,
            "panels": {
                "sidebar": self.show_sidebar,
                "side_view": self.side_view.key(),
                "chat": self.chat_open,
                "bottom": self.bottom_open,
                "bottom_tab": self.bottom_tab.key(),
                "thread_info": self.show_thread_info,
            },
            "dock_tabs": self.dock.tabs.iter().map(|tab| tab.pane.label()).collect::<Vec<_>>(),
            "dock_active": self.dock.active_pane().map(|pane| pane.label()),
            "open_files": open_files,
            "notifications": {
                "open": self.notice_center.is_open(),
                "unread": self.notice_center.unread(),
                "latest": self.notice_center.latest_messages(NOTICES_REPORTED),
            },
        })
    }
}
