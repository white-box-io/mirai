//! The window layout that survives a restart, in one small file (`layout.json` in the Mirai folder):
//! window frame, side bar and its view, editor area tabs, bottom panel, chat panel and thread details.

mod writer;

use std::path::{Path, PathBuf};
use std::sync::Mutex;

#[derive(Debug, Clone, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub(crate) struct LayoutState {
    /// [x, y, width, height] in logical pixels while not maximized; empty = default.
    #[serde(default)]
    pub window_frame: Vec<f32>,
    #[serde(default)]
    pub window_maximized: bool,
    #[serde(default)]
    pub sidebar_width: f32,
    #[serde(default)]
    pub sidebar_hidden: bool,
    #[serde(default)]
    pub dock_width: f32,
    #[serde(default)]
    pub dock_hidden: bool,
    #[serde(default)]
    pub dock_maximized: bool,
    #[serde(default)]
    pub dock_tabs: Vec<String>,
    #[serde(default)]
    pub dock_active: usize,
    #[serde(default)]
    pub problems_open: bool,
    #[serde(default)]
    pub problems_height: f32,
    #[serde(default)]
    pub thread_info_open: bool,
    /// The left side bar's view: threads, explorer, search or git.
    #[serde(default)]
    pub side_view: String,
    #[serde(default)]
    pub bottom_open: bool,
    /// The bottom panel's tab in front: terminal or problems.
    #[serde(default)]
    pub bottom_tab: String,
    #[serde(default)]
    pub bottom_terminal: u32,
    #[serde(default)]
    pub chat_hidden: bool,
}

fn state_path() -> PathBuf {
    paths::mirai_dir().join("layout.json")
}

/// The newest layout in memory; the file follows on a background thread.
static LAYOUT_CACHE: Mutex<Option<LayoutState>> = Mutex::new(None);
static LAYOUT_WRITER: Mutex<Option<std::sync::mpsc::Sender<writer::Request>>> = Mutex::new(None);

fn layout_cache() -> std::sync::MutexGuard<'static, Option<LayoutState>> {
    LAYOUT_CACHE.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn remember(state: &LayoutState) {
    *layout_cache() = Some(state.clone());
}

fn writer_sender() -> Option<std::sync::mpsc::Sender<writer::Request>> {
    let mut writer = LAYOUT_WRITER.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    if writer.is_none() {
        *writer = writer::spawn(state_path());
    }
    writer.clone()
}

impl LayoutState {
    /// The saved layout, or None before the first save. The in-memory state wins while a write is queued.
    pub(crate) fn load() -> Option<Self> {
        if let Some(state) = layout_cache().clone() {
            return Some(state);
        }
        let state = Self::read_from(&state_path());
        if let Some(state) = &state {
            remember(state);
        }
        state
    }

    pub(crate) fn save(&self) {
        remember(self);
        let queued = writer_sender().is_some_and(|sender| sender.send(writer::Request::Save(self.clone())).is_ok());
        if !queued {
            writer::write_state(&state_path(), self);
        }
    }

    /// Loads, lets `change` edit, and queues a save. Starts from the old preferences when there is no file yet.
    pub(crate) fn update(change: impl FnOnce(&mut Self)) {
        let mut state = Self::load().unwrap_or_else(|| Self::from_preferences(&agent::store::load_preferences()));
        change(&mut state);
        state.save();
    }

    /// Blocks until the queued layout write has reached the disk.
    pub(crate) fn flush() {
        if let Some(sender) = writer_sender() {
            writer::flush(&sender);
        }
    }

    /// Puts the saved layout over the preferences the window starts from.
    pub(crate) fn apply_to(&self, preferences: &mut agent::store::Preferences) {
        preferences.sidebar_width = self.sidebar_width;
        preferences.sidebar_hidden = self.sidebar_hidden;
        preferences.claude_panel_width = self.dock_width;
        preferences.claude_panel_hidden = self.dock_hidden;
        preferences.dock_tabs = self.dock_tabs.clone();
        preferences.dock_active = self.dock_active;
        preferences.problems_panel_height = self.problems_height;
        preferences.window_frame = self.window_frame.clone();
        preferences.window_not_maximized = !self.window_maximized && !self.window_frame.is_empty();
    }

    pub(crate) fn from_preferences(preferences: &agent::store::Preferences) -> Self {
        Self {
            window_frame: preferences.window_frame.clone(),
            window_maximized: !preferences.window_not_maximized,
            sidebar_width: preferences.sidebar_width,
            sidebar_hidden: preferences.sidebar_hidden,
            dock_width: preferences.claude_panel_width,
            dock_hidden: preferences.claude_panel_hidden,
            dock_tabs: preferences.dock_tabs.clone(),
            dock_active: preferences.dock_active,
            problems_height: preferences.problems_panel_height,
            ..Self::default()
        }
    }

    fn read_from(path: &Path) -> Option<Self> {
        paths::safe_file::read_or_quarantine(path, |text| serde_json::from_str(text).ok())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layout_round_trips_through_the_file() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("layout.json");
        let state = LayoutState {
            window_frame: vec![10., 20., 1200., 800.],
            window_maximized: false,
            sidebar_width: 301.,
            sidebar_hidden: true,
            dock_width: 555.,
            dock_hidden: false,
            dock_maximized: true,
            dock_tabs: vec!["browser|https://example.com".into(), "terminal".into()],
            dock_active: 1,
            problems_open: true,
            problems_height: 222.,
            thread_info_open: true,
            side_view: "explorer".into(),
            bottom_open: true,
            bottom_tab: "problems".into(),
            bottom_terminal: 3,
            chat_hidden: true,
        };
        assert!(writer::write_state(&path, &state));
        assert_eq!(LayoutState::read_from(&path), Some(state));
    }

    #[test]
    fn missing_or_broken_file_gives_none() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("layout.json");
        assert_eq!(LayoutState::read_from(&path), None);
        std::fs::write(&path, "{ not json").unwrap();
        assert_eq!(LayoutState::read_from(&path), None);
    }

    #[test]
    fn apply_to_sets_the_start_preferences() {
        let state = LayoutState { window_frame: vec![1., 2., 900., 700.], sidebar_width: 280., dock_width: 480., dock_active: 2, ..Default::default() };
        let mut preferences = agent::store::Preferences::default();
        state.apply_to(&mut preferences);
        assert_eq!(preferences.sidebar_width, 280.);
        assert_eq!(preferences.claude_panel_width, 480.);
        assert_eq!(preferences.dock_active, 2);
        assert!(preferences.window_not_maximized);
    }
}
