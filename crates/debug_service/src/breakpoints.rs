//! Per-project breakpoints and exception breakpoint filters, loaded lazily from
//! `<project>/.mirai/breakpoints.json` and saved back on change.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use vscode_debug::model::generate_uuid;

fn default_true() -> bool {
    true
}

/// One source breakpoint.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Breakpoint {
    #[serde(default)]
    pub id: String,
    pub file: String,
    pub line: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub condition: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hit_count: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub log_message: Option<String>,
    #[serde(default = "default_true")]
    pub enabled: bool,
}

impl Breakpoint {
    pub fn new(file: impl Into<String>, line: u32) -> Self {
        Breakpoint {
            id: generate_uuid(),
            file: file.into(),
            line,
            condition: None,
            hit_count: None,
            log_message: None,
            enabled: true,
        }
    }

    fn ensure_id(&mut self) -> bool {
        if self.id.is_empty() {
            self.id = generate_uuid();
            true
        } else {
            false
        }
    }
}

/// An exception breakpoint filter the user enabled or disabled.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct ExceptionFilter {
    pub filter: String,
    #[serde(default)]
    pub label: String,
    #[serde(default)]
    pub enabled: bool,
}

#[derive(Default, Serialize, Deserialize)]
struct StoredBreakpoints {
    #[serde(default)]
    breakpoints: Vec<Breakpoint>,
    #[serde(default)]
    exception_filters: Vec<ExceptionFilter>,
}

/// A project's breakpoints. Reading touches the disk on first access only; saving is explicit.
pub struct BreakpointStore {
    project_root: PathBuf,
    loaded: Option<StoredBreakpoints>,
    dirty: bool,
}

impl BreakpointStore {
    pub fn new(project_root: impl Into<PathBuf>) -> Self {
        BreakpointStore {
            project_root: project_root.into(),
            loaded: None,
            dirty: false,
        }
    }

    pub fn path(&self) -> PathBuf {
        self.project_root.join(".mirai").join("breakpoints.json")
    }

    pub fn is_loaded(&self) -> bool {
        self.loaded.is_some()
    }

    fn data(&mut self) -> &mut StoredBreakpoints {
        if self.loaded.is_none() {
            let mut stored = read_file(&self.path());
            for breakpoint in &mut stored.breakpoints {
                if breakpoint.ensure_id() {
                    self.dirty = true;
                }
            }
            self.loaded = Some(stored);
        }
        self.loaded.as_mut().expect("loaded above")
    }

    pub fn breakpoints(&mut self) -> Vec<Breakpoint> {
        self.data().breakpoints.clone()
    }

    pub fn replace_file_breakpoints(&mut self, file: &str, mut breakpoints: Vec<Breakpoint>) -> Vec<Breakpoint> {
        let stored = self.data();
        stored.breakpoints.retain(|breakpoint| breakpoint.file != file);
        let mut kept = Vec::new();
        for mut breakpoint in breakpoints.drain(..) {
            breakpoint.file = file.to_owned();
            if breakpoint.id.is_empty() || stored.breakpoints.iter().any(|known| known.id == breakpoint.id) || kept.iter().any(|known: &Breakpoint| known.id == breakpoint.id) {
                breakpoint.id = generate_uuid();
            }
            if kept.iter().any(|known: &Breakpoint| known.line == breakpoint.line) {
                continue;
            }
            kept.push(breakpoint);
        }
        kept.sort_by_key(|breakpoint| breakpoint.line);
        stored.breakpoints.extend(kept.iter().cloned());
        self.dirty = true;
        kept
    }

    pub fn add_breakpoint(&mut self, mut breakpoint: Breakpoint) -> Breakpoint {
        {
            let stored = self.data();
            stored.breakpoints.retain(|known| known.file != breakpoint.file || known.line != breakpoint.line);
        }
        let used = self.data().breakpoints.iter().any(|known| known.id == breakpoint.id);
        if breakpoint.id.is_empty() || used {
            breakpoint.id = generate_uuid();
        }
        let returned = breakpoint.clone();
        self.data().breakpoints.push(breakpoint);
        self.dirty = true;
        returned
    }

    pub fn remove_breakpoint(&mut self, id: &str) -> Option<Breakpoint> {
        let stored = self.data();
        let index = stored.breakpoints.iter().position(|breakpoint| breakpoint.id == id)?;
        let removed = stored.breakpoints.remove(index);
        self.dirty = true;
        Some(removed)
    }

    pub fn set_enabled(&mut self, id: &str, enabled: bool) -> Option<Breakpoint> {
        let stored = self.data();
        let breakpoint = stored.breakpoints.iter_mut().find(|breakpoint| breakpoint.id == id)?;
        let changed = breakpoint.enabled != enabled;
        if changed {
            breakpoint.enabled = enabled;
        }
        let result = breakpoint.clone();
        if changed {
            self.dirty = true;
        }
        Some(result)
    }

    pub fn exception_filters(&mut self) -> Vec<ExceptionFilter> {
        self.data().exception_filters.clone()
    }

    /// Adds a filter the adapter reported; an existing filter keeps the user's enabled state.
    pub fn observe_filter(&mut self, filter: &str, label: &str, default_enabled: bool) -> bool {
        let stored = self.data();
        if stored.exception_filters.iter().any(|known| known.filter == filter) {
            return false;
        }
        stored.exception_filters.push(ExceptionFilter {
            filter: filter.to_owned(),
            label: label.to_owned(),
            enabled: default_enabled,
        });
        self.dirty = true;
        true
    }

    pub fn set_exception_filter(&mut self, filter: &str, enabled: bool) -> Option<ExceptionFilter> {
        let stored = self.data();
        let entry = stored.exception_filters.iter_mut().find(|known| known.filter == filter)?;
        let changed = entry.enabled != enabled;
        if changed {
            entry.enabled = enabled;
        }
        let result = entry.clone();
        if changed {
            self.dirty = true;
        }
        Some(result)
    }

    pub fn save(&mut self) -> Result<(), String> {
        if !self.dirty {
            return Ok(());
        }
        let path = self.path();
        let stored = self.data();
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|error| format!("Couldn't create {}: {error}", parent.display()))?;
        }
        let text = serde_json::to_string_pretty(stored).map_err(|error| error.to_string())?;
        fs::write(&path, text).map_err(|error| format!("Couldn't save {}: {error}", path.display()))?;
        self.dirty = false;
        Ok(())
    }
}

fn read_file(path: &Path) -> StoredBreakpoints {
    match fs::read_to_string(path) {
        Ok(text) => serde_json::from_str(&text).unwrap_or_default(),
        Err(error) if error.kind() == io::ErrorKind::NotFound => StoredBreakpoints::default(),
        Err(_) => StoredBreakpoints::default(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_root(name: &str) -> PathBuf {
        let root = std::env::temp_dir().join(format!("mirai-breakpoints-{name}-{}", generate_uuid()));
        fs::create_dir_all(&root).unwrap();
        root
    }

    #[test]
    fn loads_lazily_and_round_trips() {
        let root = temp_root("roundtrip");
        let mut store = BreakpointStore::new(&root);
        assert!(!store.is_loaded(), "new store touches nothing");
        assert!(store.breakpoints().is_empty());
        assert!(store.is_loaded());

        let mut breakpoint = Breakpoint::new(root.join("a.js").to_string_lossy().to_string(), 10);
        breakpoint.condition = Some("x > 1".into());
        breakpoint.hit_count = Some("3".into());
        breakpoint.log_message = Some("x={x}".into());
        let added = store.add_breakpoint(breakpoint);
        store.save().unwrap();

        let mut reloaded = BreakpointStore::new(&root);
        assert!(!reloaded.is_loaded());
        let breakpoints = reloaded.breakpoints();
        assert_eq!(breakpoints.len(), 1);
        assert_eq!(breakpoints[0], added);
        assert_eq!(breakpoints[0].condition.as_deref(), Some("x > 1"));
        assert_eq!(breakpoints[0].hit_count.as_deref(), Some("3"));
        assert_eq!(breakpoints[0].log_message.as_deref(), Some("x={x}"));
        assert!(reloaded.set_enabled(&added.id, false).is_some());
        assert!(!reloaded.breakpoints()[0].enabled);
        assert!(reloaded.remove_breakpoint(&added.id).is_some());
        fs::remove_dir_all(root).ok();
    }

    #[test]
    fn replaces_file_breakpoints_and_keeps_filters() {
        let root = temp_root("file");
        let file = root.join("b.js").to_string_lossy().to_string();
        let mut store = BreakpointStore::new(&root);
        store.replace_file_breakpoints(&file, vec![Breakpoint::new(&file, 5), Breakpoint::new(&file, 2), Breakpoint::new(&file, 2)]);
        let kept = store.breakpoints_for_test(&file);
        assert_eq!(kept.iter().map(|breakpoint| breakpoint.line).collect::<Vec<_>>(), vec![2, 5]);

        assert!(store.observe_filter("uncaught", "Uncaught", true));
        assert!(!store.observe_filter("uncaught", "Uncaught", false));
        assert_eq!(store.exception_filters()[0].enabled, true);
        store.set_exception_filter("uncaught", false);
        assert_eq!(store.exception_filters()[0].enabled, false);
        fs::remove_dir_all(root).ok();
    }

    impl BreakpointStore {
        fn breakpoints_for_test(&mut self, file: &str) -> Vec<Breakpoint> {
            self.breakpoints().into_iter().filter(|breakpoint| breakpoint.file == file).collect()
        }
    }
}
