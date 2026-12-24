//! What the window remembers between runs: open tabs, the shown thread, the panels, the sidebar tab, threads
//! brought back from Projects and snoozed items. Kept in `~/.mirai/mmwm-layout.json`, written in the background.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

use gpui_kit::*;
use serde::{Deserialize, Serialize};

use super::MmwmWindow;
use crate::sidebar::SidebarTab;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SavedLayout {
    pub show_sidebar: bool,
    pub show_right_panel: bool,
    pub side_by_side: bool,
    pub sidebar_tab: SidebarTab,
    pub tabs: Vec<String>,
    pub shown_thread: Option<String>,
    /// Older threads opened again from Projects: they show in Running.
    pub brought_back: HashSet<String>,
    /// Needs you items put off: (item key, unix time it comes back).
    pub snoozed: HashMap<String, u64>,
}

impl Default for SavedLayout {
    fn default() -> Self {
        Self {
            show_sidebar: true,
            show_right_panel: true,
            side_by_side: false,
            sidebar_tab: SidebarTab::default(),
            tabs: Vec::new(),
            shown_thread: None,
            brought_back: HashSet::new(),
            snoozed: HashMap::new(),
        }
    }
}

fn layout_file() -> PathBuf {
    paths::mirai_dir().join("mmwm-layout.json")
}

pub fn load() -> SavedLayout {
    std::fs::read_to_string(layout_file()).ok().and_then(|text| serde_json::from_str(&text).ok()).unwrap_or_default()
}

fn write(layout: &SavedLayout) {
    let Ok(text) = serde_json::to_string_pretty(layout) else { return };
    if let Err(error) = paths::safe_file::atomic_write(&layout_file(), text.as_bytes()) {
        eprintln!("Mirai could not save the multi work mode layout: {error}");
    }
}

impl MmwmWindow {
    fn layout_now(&self) -> SavedLayout {
        SavedLayout {
            show_sidebar: self.show_sidebar,
            show_right_panel: self.show_right_panel,
            side_by_side: self.review.side_by_side,
            sidebar_tab: self.sidebar.tab,
            tabs: self.tabs.clone(),
            shown_thread: self.page().thread_id().map(String::from),
            brought_back: self.brought_back.clone(),
            snoozed: self.snoozed.clone(),
        }
    }

    /// Writes the layout when it changed since the last write.
    pub(crate) fn save_layout(&mut self, cx: &mut Context<Self>) {
        let layout = self.layout_now();
        if layout == self.saved_layout {
            return;
        }
        self.saved_layout = layout.clone();
        cx.background_executor().spawn(async move { write(&layout) }).detach();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn an_old_or_broken_file_still_opens() {
        let layout: SavedLayout = serde_json::from_str(r#"{"tabs":["a"],"unknown":1}"#).unwrap();
        assert_eq!(layout.tabs, ["a"]);
        assert!(layout.show_sidebar);
    }
}
