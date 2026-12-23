//! The extension tabs of the right panel (Claude Code, Antigravity, ...) come back after a restart, each in its own
//! project. They are kept by container id, because container indices change when extensions are added or removed, in
//! `~/.mirai/extension-dock-tabs.json`, and put back once the extensions' contributions have been read. A tab that
//! came back starts its extension only when it first shows.

use std::path::PathBuf;

use gpui_kit::App;
use serde::{Deserialize, Serialize};

use crate::MiraiWindow;
use crate::project_focus::normalize_folder;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct SavedTab {
    container: String,
    folder: String,
    number: usize,
    /// In front in its project.
    #[serde(default)]
    active: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct SavedDockTabs {
    #[serde(default)]
    tabs: Vec<SavedTab>,
    /// Up to 1.36.0: container ids without a project. Read once, never written.
    #[serde(default, skip_serializing)]
    open: Vec<String>,
    #[serde(default, skip_serializing)]
    active: Option<String>,
}

impl SavedDockTabs {
    /// The tabs to put back; ones saved without a project go to `project`.
    fn into_tabs(self, project: &str) -> Vec<SavedTab> {
        let old_active = self.active;
        let old = self.open.into_iter().map(|container| SavedTab { active: old_active.as_ref() == Some(&container), container, folder: project.to_string(), number: 1 });
        self.tabs.into_iter().chain(old).collect()
    }
}

fn tabs_file() -> Option<PathBuf> {
    let home = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME"))?;
    Some(PathBuf::from(home).join(".mirai").join("extension-dock-tabs.json"))
}

/// The tabs saved last time; None when there were none.
pub(crate) fn load_saved_dock_tabs() -> Option<SavedDockTabs> {
    let text = std::fs::read_to_string(tabs_file()?).ok()?;
    serde_json::from_str::<SavedDockTabs>(&text).ok().filter(|saved| !saved.open.is_empty() || !saved.tabs.is_empty())
}

fn write_saved_dock_tabs(saved: &SavedDockTabs) {
    let Some(file) = tabs_file() else { return };
    if let Some(folder) = file.parent() {
        let _ = std::fs::create_dir_all(folder);
    }
    if let Ok(text) = serde_json::to_string_pretty(saved) {
        let _ = paths::safe_file::atomic_write(&file, text.as_bytes());
    }
}

impl MiraiWindow {
    /// Called every frame: puts the saved tabs back once contributions are read, then writes the open tabs when
    /// they change. Nothing is written before the restore, so an early empty frame can't wipe the saved tabs.
    pub(crate) fn keep_dock_ext_tabs(&mut self, cx: &App) {
        if self.dock_ext_memory.pending.is_some() {
            if self.ext_host.read(cx).contributions.containers.is_empty() {
                return;
            }
            self.restore_dock_ext_tabs(cx);
        }
        let saved = self.dock_tabs_to_save();
        if self.dock_ext_memory.written.as_ref() == Some(&saved) {
            return;
        }
        // The first look after start only remembers what shows, unless it differs from the file.
        if self.dock_ext_memory.written.is_some() || load_saved_dock_tabs().unwrap_or_default() != saved {
            write_saved_dock_tabs(&saved);
        }
        self.dock_ext_memory.written = Some(saved);
    }

    /// Tabs of extensions that are gone are dropped.
    fn restore_dock_ext_tabs(&mut self, cx: &App) {
        let Some(saved) = self.dock_ext_memory.pending.take() else { return };
        let installed: Vec<String> = self.ext_host.read(cx).contributions.containers.iter().map(|container| container.id.clone()).collect();
        for tab in saved.into_tabs(&self.project_root).into_iter().filter(|tab| installed.contains(&tab.container)) {
            let project = normalize_folder(&tab.folder);
            let id = self.add_dock_ext_tab(tab.container, tab.folder, Some(tab.number));
            if tab.active {
                self.dock_ext_memory.last_active.insert(project, id);
            }
        }
        if self.dock_ext.is_none() {
            self.dock_ext = self.dock_ext_memory.last_active.get(&normalize_folder(&self.project_root)).copied();
        }
    }

    fn dock_tabs_to_save(&self) -> SavedDockTabs {
        let active: Vec<u32> = self.dock_ext_memory.last_active.values().copied().collect();
        let tabs = self.dock_ext_tabs.iter().map(|tab| SavedTab { container: tab.container.clone(), folder: tab.folder.clone(), number: tab.number, active: active.contains(&tab.id) }).collect();
        SavedDockTabs { tabs, ..Default::default() }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn tabs_saved_without_a_project_go_to_the_open_one() {
        let saved: SavedDockTabs = serde_json::from_str(r#"{ "open": ["claude", "kilo"], "active": "kilo" }"#).unwrap();
        let tabs = saved.into_tabs("f:/code");
        assert_eq!(tabs.iter().map(|tab| (tab.container.as_str(), tab.folder.as_str(), tab.active)).collect::<Vec<_>>(), [("claude", "f:/code", false), ("kilo", "f:/code", true)]);
    }

    #[::core::prelude::v1::test]
    fn two_tabs_of_one_extension_are_both_kept() {
        let tab = |folder: &str, number| SavedTab { container: "claude".into(), folder: folder.into(), number, active: number == 2 };
        let saved = SavedDockTabs { tabs: vec![tab("a", 1), tab("a", 2), tab("b", 1)], ..Default::default() };
        let read: SavedDockTabs = serde_json::from_str(&serde_json::to_string(&saved).unwrap()).unwrap();
        assert_eq!(read, saved);
    }
}
