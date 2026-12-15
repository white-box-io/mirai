//! The window layout that survives a restart, in one small file (`layout.json` in the Mirai folder):
//! window frame, side bar and its view, editor area tabs, bottom panel, chat panel and thread details.

use std::path::{Path, PathBuf};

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

impl LayoutState {
    /// The saved layout, or None before the first save.
    pub(crate) fn load() -> Option<Self> {
        Self::read_from(&state_path())
    }

    pub(crate) fn save(&self) {
        self.write_to(&state_path());
    }

    /// Loads, lets `change` edit, and saves. Starts from the old preferences when there is no file yet.
    pub(crate) fn update(change: impl FnOnce(&mut Self)) {
        let mut state = Self::load().unwrap_or_else(|| Self::from_preferences(&agent::store::load_preferences()));
        change(&mut state);
        state.save();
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

    fn write_to(&self, path: &Path) {
        let Ok(bytes) = serde_json::to_vec_pretty(self) else { return };
        if let Err(error) = paths::safe_file::atomic_write(path, &bytes) {
            eprintln!("could not save {}: {error}", path.display());
        }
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
        state.write_to(&path);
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
