//! Thread groups (named, coloured, one project each) and the recently opened threads, in `~/.mirai/thread_groups.json`.

use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GroupColor {
    Ink,
    Gray,
    Green,
    Amber,
    Red,
    Purple,
    #[serde(other)]
    Unknown,
}

impl GroupColor {
    pub fn shown(self) -> GroupColor {
        if self == Self::Unknown { Self::Gray } else { self }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ThreadGroup {
    pub id: String,
    pub project: String,
    pub name: String,
    pub color: GroupColor,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize, Default)]
pub struct GroupsFile {
    #[serde(default)]
    pub groups: Vec<ThreadGroup>,
    #[serde(default)]
    pub recent: Vec<String>,
}

pub fn load(path: &Path) -> GroupsFile {
    std::fs::read_to_string(path).ok().and_then(|text| serde_json::from_str(&text).ok()).unwrap_or_default()
}

pub fn save(path: &Path, groups: &GroupsFile) -> std::io::Result<()> {
    let bytes = serde_json::to_vec_pretty(groups).map_err(std::io::Error::other)?;
    paths::safe_file::atomic_write(path, &bytes)
}

pub fn save_in_background(groups: GroupsFile) {
    static NEXT_SNAPSHOT: AtomicU64 = AtomicU64::new(1);
    static LAST_WRITTEN: Mutex<u64> = Mutex::new(0);
    let snapshot = NEXT_SNAPSHOT.fetch_add(1, Ordering::SeqCst);
    std::thread::spawn(move || {
        let mut last_written = LAST_WRITTEN.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        if snapshot > *last_written {
            let _ = save(&default_path(), &groups);
            *last_written = snapshot;
        }
    });
}

#[cfg(not(test))]
pub fn default_path() -> PathBuf {
    paths::mirai_dir().join("thread_groups.json")
}

#[cfg(test)]
pub fn default_path() -> PathBuf {
    std::env::temp_dir().join(format!("mirai-hub-tests-{}", std::process::id())).join("thread_groups.json")
}

impl GroupsFile {
    pub fn create(&mut self, project: &str, name: &str, color: GroupColor) -> ThreadGroup {
        let name = name.trim();
        let group = ThreadGroup {
            id: format!("g-{}-{}", std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_millis(), self.groups.len() + 1),
            project: project.into(),
            name: if name.is_empty() { "New group".into() } else { name.into() },
            color,
        };
        self.groups.push(group.clone());
        group
    }

    pub fn rename(&mut self, id: &str, name: &str) -> bool {
        let Some(group) = self.groups.iter_mut().find(|group| group.id == id) else { return false };
        let name = name.trim();
        group.name = if name.is_empty() { "New group".into() } else { name.into() };
        true
    }

    pub fn set_color(&mut self, id: &str, color: GroupColor) -> bool {
        let Some(group) = self.groups.iter_mut().find(|group| group.id == id) else { return false };
        group.color = color;
        true
    }

    pub fn delete(&mut self, id: &str) -> bool {
        let count_before = self.groups.len();
        self.groups.retain(|group| group.id != id);
        count_before != self.groups.len()
    }

    pub fn in_project(&self, project: &str) -> Vec<ThreadGroup> {
        self.groups.iter().filter(|group| group.project == project).cloned().collect()
    }

    pub fn project_of(&self, id: &str) -> Option<&str> {
        self.groups.iter().find(|group| group.id == id).map(|group| group.project.as_str())
    }

    pub fn touch_recent(&mut self, thread_id: &str) {
        self.recent.retain(|recent_id| recent_id != thread_id);
        self.recent.insert(0, thread_id.into());
        self.recent.truncate(30);
    }
}

pub fn next_recent(recent: &[String], current: Option<&str>, back: bool) -> Option<String> {
    if recent.is_empty() { return None; }
    let current_index = current.and_then(|current| recent.iter().position(|thread_id| thread_id == current));
    let index = match current_index {
        None => 0,
        Some(index) if back => (index + recent.len() - 1) % recent.len(),
        Some(index) => (index + 1) % recent.len(),
    };
    Some(recent[index].clone())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn color_shows_unknown_as_gray() {
        let color: GroupColor = serde_json::from_str("\"future_color\"").unwrap();
        assert_eq!(color.shown(), GroupColor::Gray);
    }

    #[test]
    fn create_trims_and_defaults_name() {
        let mut file = GroupsFile::default();
        assert_eq!(file.create("project", "  Work  ", GroupColor::Ink).name, "Work");
        assert_eq!(file.create("project", " ", GroupColor::Gray).name, "New group");
        assert!(file.groups[0].id.starts_with("g-"));
    }

    #[test]
    fn rename_and_set_color_report_matches() {
        let mut file = GroupsFile::default();
        let group = file.create("p", "Old", GroupColor::Ink);
        assert!(file.rename(&group.id, " New "));
        assert_eq!(file.groups[0].name, "New");
        assert!(file.set_color(&group.id, GroupColor::Red));
        assert_eq!(file.groups[0].color, GroupColor::Red);
        assert!(!file.rename("missing", "x"));
        assert!(!file.set_color("missing", GroupColor::Gray));
    }

    #[test]
    fn delete_project_queries_and_recent_work() {
        let mut file = GroupsFile::default();
        let group = file.create("p", "One", GroupColor::Amber);
        file.create("q", "Two", GroupColor::Green);
        assert_eq!(file.in_project("p").len(), 1);
        assert_eq!(file.project_of(&group.id), Some("p"));
        assert!(file.delete(&group.id));
        assert!(!file.delete(&group.id));
        file.touch_recent("a"); file.touch_recent("b"); file.touch_recent("a");
        assert_eq!(file.recent, vec!["a", "b"]);
        for index in 0..35 { file.touch_recent(&index.to_string()); }
        assert_eq!(file.recent.len(), 30);
    }

    #[test]
    fn next_recent_wraps_in_both_directions() {
        let recent = vec!["a".into(), "b".into(), "c".into()];
        assert_eq!(next_recent(&recent, None, true), Some("a".into()));
        assert_eq!(next_recent(&recent, Some("c"), false), Some("a".into()));
        assert_eq!(next_recent(&recent, Some("a"), true), Some("c".into()));
        assert_eq!(next_recent(&[], None, false), None);
    }

    #[test]
    fn missing_and_bad_files_load_empty() {
        let path = std::env::temp_dir().join(format!("thread-groups-bad-{}.json", std::process::id()));
        let _ = std::fs::remove_file(&path);
        assert_eq!(load(&path), GroupsFile::default());
        std::fs::write(&path, "{bad").expect("write invalid JSON");
        assert_eq!(load(&path), GroupsFile::default());
        let _ = std::fs::remove_file(path);
    }
}
