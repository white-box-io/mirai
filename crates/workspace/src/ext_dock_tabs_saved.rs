//! The extension tabs open in the right panel (Claude Code, Antigravity, ...) come back after a restart. They are
//! kept by container id, because container indices change when extensions are added or removed, in
//! `~/.mirai/extension-dock-tabs.json`, and put back once the extensions' contributions have been read.

use std::path::PathBuf;

use gpui_kit::App;
use serde::{Deserialize, Serialize};

use crate::MiraiWindow;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct SavedDockTabs {
    #[serde(default)]
    open: Vec<String>,
    #[serde(default)]
    active: Option<String>,
}

fn tabs_file() -> Option<PathBuf> {
    let home = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME"))?;
    Some(PathBuf::from(home).join(".mirai").join("extension-dock-tabs.json"))
}

/// The tabs saved last time; None when there were none.
pub(crate) fn load_saved_dock_tabs() -> Option<SavedDockTabs> {
    let text = std::fs::read_to_string(tabs_file()?).ok()?;
    serde_json::from_str::<SavedDockTabs>(&text).ok().filter(|saved| !saved.open.is_empty())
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

/// The saved ids as indices into `ids`, in order; ids no longer contributed are dropped.
fn resolve(saved: &SavedDockTabs, ids: &[&str]) -> (Vec<u16>, Option<u16>) {
    let index_of = |id: &str| ids.iter().position(|known| *known == id).and_then(|index| u16::try_from(index).ok());
    (saved.open.iter().filter_map(|id| index_of(id)).collect(), saved.active.as_deref().and_then(index_of))
}

impl MiraiWindow {
    /// Called every frame: puts the saved tabs back once contributions are read, then writes the open tabs when
    /// they change. Nothing is written before the restore, so an early empty frame can't wipe the saved tabs.
    pub(crate) fn keep_dock_ext_tabs(&mut self, cx: &App) {
        if let Some(saved) = self.pending_dock_tabs.as_ref() {
            let host = self.ext_host.read(cx);
            if host.contributions.containers.is_empty() {
                return;
            }
            let ids: Vec<&str> = host.contributions.containers.iter().map(|container| container.id.as_str()).collect();
            let (open, active) = resolve(saved, &ids);
            for index in open {
                if !self.dock_ext_tabs.contains(&index) {
                    self.dock_ext_tabs.push(index);
                }
            }
            if self.dock_ext.is_none() {
                self.dock_ext = active;
            }
            self.pending_dock_tabs = None;
        }
        let shown = (self.dock_ext_tabs.as_slice(), self.dock_ext);
        if self.dock_tabs_written.as_ref().is_some_and(|(tabs, active)| (tabs.as_slice(), *active) == shown) {
            return;
        }
        let host = self.ext_host.read(cx);
        let id = |index: &u16| host.contributions.containers.get(*index as usize).map(|container| container.id.clone());
        let saved = SavedDockTabs { open: self.dock_ext_tabs.iter().filter_map(id).collect(), active: self.dock_ext.as_ref().and_then(id) };
        // The first look after start only remembers what shows, unless it differs from the file.
        if self.dock_tabs_written.is_some() || load_saved_dock_tabs().unwrap_or_default() != saved {
            write_saved_dock_tabs(&saved);
        }
        self.dock_tabs_written = Some((self.dock_ext_tabs.clone(), self.dock_ext));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn saved_ids_become_the_new_indices() {
        let saved = SavedDockTabs { open: vec!["claude".into(), "gone".into(), "kilo".into()], active: Some("kilo".into()) };
        let (open, active) = resolve(&saved, &["explorer", "kilo", "claude"]);
        assert_eq!(open, vec![2, 1]);
        assert_eq!(active, Some(1));
    }
}
