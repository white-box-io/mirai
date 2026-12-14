//! Per-project todos and notes, saved to `~/.mirai/projects/<project-key>/todos.json`.
//! The window and the `todo_*` MCP tools both read and write this file.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    Backlog,
    #[default]
    Todo,
    InProgress,
    Done,
    Cancelled,
}

impl Status {
    pub const ALL: [Status; 5] = [Status::Backlog, Status::Todo, Status::InProgress, Status::Done, Status::Cancelled];

    pub fn label(self) -> &'static str {
        match self {
            Status::Backlog => "Backlog",
            Status::Todo => "Todo",
            Status::InProgress => "In progress",
            Status::Done => "Done",
            Status::Cancelled => "Cancelled",
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            Status::Backlog => "backlog",
            Status::Todo => "todo",
            Status::InProgress => "in_progress",
            Status::Done => "done",
            Status::Cancelled => "cancelled",
        }
    }

    pub fn parse(text: &str) -> Option<Status> {
        let wanted = text.trim().to_lowercase().replace([' ', '-'], "_");
        Status::ALL.into_iter().find(|status| status.key() == wanted)
    }

    pub fn next(self) -> Status {
        let position = Status::ALL.iter().position(|status| *status == self).unwrap_or(0);
        Status::ALL[(position + 1) % Status::ALL.len()]
    }

    pub fn is_open(self) -> bool {
        !matches!(self, Status::Done | Status::Cancelled)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Priority {
    #[default]
    None,
    Low,
    Medium,
    High,
    Urgent,
}

impl Priority {
    pub const ALL: [Priority; 5] = [Priority::None, Priority::Low, Priority::Medium, Priority::High, Priority::Urgent];

    pub fn label(self) -> &'static str {
        match self {
            Priority::None => "No priority",
            Priority::Low => "Low",
            Priority::Medium => "Medium",
            Priority::High => "High",
            Priority::Urgent => "Urgent",
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            Priority::None => "none",
            Priority::Low => "low",
            Priority::Medium => "medium",
            Priority::High => "high",
            Priority::Urgent => "urgent",
        }
    }

    pub fn parse(text: &str) -> Option<Priority> {
        let wanted = text.trim().to_lowercase();
        Priority::ALL.into_iter().find(|priority| priority.key() == wanted)
    }

    pub fn next(self) -> Priority {
        let position = Priority::ALL.iter().position(|priority| *priority == self).unwrap_or(0);
        Priority::ALL[(position + 1) % Priority::ALL.len()]
    }

    /// Bars drawn in the priority icon: 0 for none, 4 for urgent.
    pub fn level(self) -> usize {
        Priority::ALL.iter().position(|priority| *priority == self).unwrap_or(0)
    }

    /// Lower sorts first: urgent before none.
    fn rank(self) -> usize {
        Priority::ALL.len() - 1 - self.level()
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Todo {
    pub id: u64,
    pub title: String,
    /// Markdown.
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub status: Status,
    #[serde(default)]
    pub priority: Priority,
    #[serde(default)]
    pub labels: Vec<String>,
    /// `YYYY-MM-DD`.
    #[serde(default)]
    pub due: Option<String>,
    #[serde(default)]
    pub created: u64,
    #[serde(default)]
    pub updated: u64,
    #[serde(default)]
    pub thread_id: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Note {
    pub id: u64,
    #[serde(default)]
    pub title: String,
    /// Markdown.
    #[serde(default)]
    pub body: String,
    #[serde(default)]
    pub pinned: bool,
    #[serde(default)]
    pub updated: u64,
}

/// What the list shows. Empty fields match everything.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Filter {
    pub status: Option<Status>,
    pub priority: Option<Priority>,
    pub label: Option<String>,
    pub query: String,
}

impl Filter {
    pub fn is_empty(&self) -> bool {
        self.status.is_none() && self.priority.is_none() && self.label.is_none() && self.query.trim().is_empty()
    }

    pub fn matches(&self, todo: &Todo, display_id: &str) -> bool {
        let query = self.query.trim().to_lowercase();
        self.status.is_none_or(|status| status == todo.status)
            && self.priority.is_none_or(|priority| priority == todo.priority)
            && self.label.as_ref().is_none_or(|label| todo.labels.iter().any(|own| own.eq_ignore_ascii_case(label)))
            && (query.is_empty() || todo.title.to_lowercase().contains(&query) || display_id.to_lowercase().contains(&query) || todo.description.to_lowercase().contains(&query))
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct TodoStore {
    #[serde(default)]
    next_todo_id: u64,
    #[serde(default)]
    next_note_id: u64,
    #[serde(default)]
    pub todos: Vec<Todo>,
    #[serde(default)]
    pub notes: Vec<Note>,
    #[serde(skip)]
    folder: String,
}

pub fn now_seconds() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|elapsed| elapsed.as_secs()).unwrap_or(0)
}

/// The folder the project's todos live in: the project folder, normalised and made file-name safe.
pub fn project_key(folder: &str) -> String {
    paths::scope::encode_component(&paths::scope::normalize(folder))
}

pub fn todos_file(folder: &str) -> PathBuf {
    paths::mirai_dir().join("projects").join(project_key(folder)).join("todos.json")
}

/// Three letters from the folder name: `F:/work/mirai` gives `MIR`.
pub fn id_prefix(folder: &str) -> String {
    let trimmed = folder.trim_end_matches(['/', '\\']);
    let name = trimmed.rsplit(['/', '\\']).next().unwrap_or_default();
    let letters: String = name.chars().filter(|letter| letter.is_ascii_alphanumeric()).take(3).collect::<String>().to_uppercase();
    if letters.is_empty() { "TODO".to_string() } else { letters }
}

impl TodoStore {
    pub fn load(folder: &str) -> Self {
        Self::load_from(&todos_file(folder), folder)
    }

    pub fn load_from(file: &Path, folder: &str) -> Self {
        let mut store: TodoStore = std::fs::read_to_string(file).ok().and_then(|text| serde_json::from_str(&text).ok()).unwrap_or_default();
        store.folder = folder.to_string();
        store.next_todo_id = store.next_todo_id.max(store.todos.iter().map(|todo| todo.id).max().unwrap_or(0));
        store.next_note_id = store.next_note_id.max(store.notes.iter().map(|note| note.id).max().unwrap_or(0));
        store
    }

    pub fn save(&self) {
        self.save_to(&todos_file(&self.folder));
    }

    pub fn save_to(&self, file: &Path) {
        let Ok(text) = serde_json::to_string_pretty(self) else { return };
        if let Some(parent) = file.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let temporary = file.with_extension("json.tmp");
        if std::fs::write(&temporary, text).is_ok() {
            let _ = std::fs::rename(&temporary, file);
        }
    }

    pub fn folder(&self) -> &str {
        &self.folder
    }

    pub fn display_id(&self, todo: &Todo) -> String {
        format!("{}-{}", id_prefix(&self.folder), todo.id)
    }

    /// Reads `MIR-12`, `mir-12` or `12`.
    pub fn parse_id(&self, text: &str) -> Option<u64> {
        let text = text.trim();
        let number = text.rsplit('-').next().unwrap_or(text);
        number.parse().ok()
    }

    pub fn add(&mut self, title: &str) -> u64 {
        self.next_todo_id += 1;
        let now = now_seconds();
        self.todos.push(Todo { id: self.next_todo_id, title: title.trim().to_string(), created: now, updated: now, ..Todo::default() });
        self.next_todo_id
    }

    pub fn get(&self, id: u64) -> Option<&Todo> {
        self.todos.iter().find(|todo| todo.id == id)
    }

    pub fn get_mut(&mut self, id: u64) -> Option<&mut Todo> {
        let todo = self.todos.iter_mut().find(|todo| todo.id == id)?;
        todo.updated = now_seconds();
        Some(todo)
    }

    /// Marks the open todo linked to this thread Done.
    pub fn finish_linked(&mut self, thread_id: &str) -> bool {
        let Some(id) = self.todos.iter().find(|todo| todo.thread_id.as_deref() == Some(thread_id) && todo.status.is_open()).map(|todo| todo.id) else { return false };
        if let Some(todo) = self.get_mut(id) {
            todo.status = Status::Done;
        }
        true
    }

    pub fn remove(&mut self, id: u64) {
        self.todos.retain(|todo| todo.id != id);
    }

    pub fn labels(&self) -> Vec<String> {
        let mut labels: Vec<String> = self.todos.iter().flat_map(|todo| todo.labels.iter().cloned()).collect();
        labels.sort_by_key(|label| label.to_lowercase());
        labels.dedup_by(|first, second| first.eq_ignore_ascii_case(second));
        labels
    }

    /// Matching todos, most urgent first, then the most recently changed.
    pub fn filtered(&self, filter: &Filter) -> Vec<&Todo> {
        let mut found: Vec<&Todo> = self.todos.iter().filter(|todo| filter.matches(todo, &self.display_id(todo))).collect();
        found.sort_by(|first, second| first.priority.rank().cmp(&second.priority.rank()).then(second.updated.cmp(&first.updated)).then(first.id.cmp(&second.id)));
        found
    }

    /// One group per status, in status order, empty groups kept.
    pub fn grouped(&self, filter: &Filter) -> Vec<(Status, Vec<&Todo>)> {
        let found = self.filtered(filter);
        Status::ALL.into_iter().map(|status| (status, found.iter().copied().filter(|todo| todo.status == status).collect())).collect()
    }

    pub fn open_count(&self) -> usize {
        self.todos.iter().filter(|todo| todo.status.is_open()).count()
    }

    pub fn add_note(&mut self, title: &str) -> u64 {
        self.next_note_id += 1;
        self.notes.push(Note { id: self.next_note_id, title: title.trim().to_string(), updated: now_seconds(), ..Note::default() });
        self.next_note_id
    }

    pub fn note(&self, id: u64) -> Option<&Note> {
        self.notes.iter().find(|note| note.id == id)
    }

    pub fn note_mut(&mut self, id: u64) -> Option<&mut Note> {
        let note = self.notes.iter_mut().find(|note| note.id == id)?;
        note.updated = now_seconds();
        Some(note)
    }

    pub fn remove_note(&mut self, id: u64) {
        self.notes.retain(|note| note.id != id);
    }

    /// Pinned notes first, then the most recently changed. `query` matches title and body.
    pub fn ordered_notes(&self, query: &str) -> Vec<&Note> {
        let query = query.trim().to_lowercase();
        let mut found: Vec<&Note> = self.notes.iter().filter(|note| query.is_empty() || note.title.to_lowercase().contains(&query) || note.body.to_lowercase().contains(&query)).collect();
        found.sort_by(|first, second| second.pinned.cmp(&first.pinned).then(second.updated.cmp(&first.updated)).then(first.id.cmp(&second.id)));
        found
    }
}

/// A linked thread finished its turn well: its open todo becomes Done. True when something changed.
pub fn finish_for_thread(folder: &str, thread_id: &str) -> bool {
    let mut store = TodoStore::load(folder);
    let changed = store.finish_linked(thread_id);
    if changed {
        store.save();
    }
    changed
}

/// When the file last changed, so a window can notice an agent's edit.
pub fn file_stamp(folder: &str) -> Option<std::time::SystemTime> {
    std::fs::metadata(todos_file(folder)).and_then(|meta| meta.modified()).ok()
}

/// Days from today for a `YYYY-MM-DD` date: negative = overdue. None when the text is not a date.
pub fn days_until(due: &str) -> Option<i64> {
    let date = chrono::NaiveDate::parse_from_str(due.trim(), "%Y-%m-%d").ok()?;
    Some((date - chrono::Local::now().date_naive()).num_days())
}

/// `YYYY-MM-DD` for today plus `days`.
pub fn date_in_days(days: i64) -> String {
    (chrono::Local::now().date_naive() + chrono::Duration::days(days)).format("%Y-%m-%d").to_string()
}

pub fn is_valid_date(text: &str) -> bool {
    chrono::NaiveDate::parse_from_str(text.trim(), "%Y-%m-%d").is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_file(name: &str) -> PathBuf {
        let folder = std::env::temp_dir().join(format!("mirai-todos-test-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        folder.join("todos.json")
    }

    fn sample() -> TodoStore {
        let mut store = TodoStore { folder: "F:/work/mirai".into(), ..TodoStore::default() };
        let first = store.add("Write docs");
        let second = store.add("Fix login");
        let third = store.add("Ship release");
        store.get_mut(first).unwrap().priority = Priority::Low;
        store.get_mut(second).unwrap().priority = Priority::Urgent;
        store.get_mut(second).unwrap().labels = vec!["bug".into()];
        store.get_mut(third).unwrap().status = Status::Done;
        store
    }

    #[test]
    fn save_then_load_keeps_everything() {
        let file = temp_file("roundtrip");
        let store = sample();
        store.save_to(&file);
        let loaded = TodoStore::load_from(&file, "F:/work/mirai");
        assert_eq!(loaded.todos.len(), 3);
        assert_eq!(loaded.get(2).unwrap().labels, vec!["bug".to_string()]);
        let mut loaded = loaded;
        assert_eq!(loaded.add("Next"), 4);
        let _ = std::fs::remove_dir_all(file.parent().unwrap());
    }

    #[test]
    fn missing_or_old_file_loads_with_defaults() {
        let file = temp_file("missing");
        assert!(TodoStore::load_from(&file, "F:/a").todos.is_empty());
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(&file, r#"{"todos":[{"id":7,"title":"old"}]}"#).unwrap();
        let mut loaded = TodoStore::load_from(&file, "F:/a");
        assert_eq!(loaded.get(7).unwrap().status, Status::Todo);
        assert_eq!(loaded.add("new"), 8);
        let _ = std::fs::remove_dir_all(file.parent().unwrap());
    }

    #[test]
    fn urgent_comes_first_inside_a_status() {
        let mut store = sample();
        let extra = store.add("Plan sprint");
        store.get_mut(extra).unwrap().priority = Priority::High;
        let groups = store.grouped(&Filter::default());
        let todo_titles: Vec<&str> = groups[1].1.iter().map(|todo| todo.title.as_str()).collect();
        assert_eq!(todo_titles, vec!["Fix login", "Plan sprint", "Write docs"]);
        assert_eq!(groups[3].1.len(), 1);
        assert!(groups[0].1.is_empty());
    }

    #[test]
    fn filter_by_status_priority_label_and_text() {
        let store = sample();
        assert_eq!(store.filtered(&Filter { status: Some(Status::Done), ..Filter::default() }).len(), 1);
        assert_eq!(store.filtered(&Filter { priority: Some(Priority::Urgent), ..Filter::default() }).len(), 1);
        assert_eq!(store.filtered(&Filter { label: Some("BUG".into()), ..Filter::default() })[0].title, "Fix login");
        assert_eq!(store.filtered(&Filter { query: "docs".into(), ..Filter::default() }).len(), 1);
        assert_eq!(store.filtered(&Filter { query: "mir-2".into(), ..Filter::default() })[0].id, 2);
        assert_eq!(store.filtered(&Filter::default()).len(), 3);
    }

    #[test]
    fn ids_read_and_show_with_a_prefix() {
        let store = sample();
        assert_eq!(store.display_id(store.get(2).unwrap()), "MIR-2");
        assert_eq!(store.parse_id("MIR-12"), Some(12));
        assert_eq!(store.parse_id("12"), Some(12));
        assert_eq!(store.parse_id("abc"), None);
    }

    #[test]
    fn notes_put_pinned_first() {
        let mut store = TodoStore::default();
        let older = store.add_note("Older");
        let newer = store.add_note("Newer");
        store.note_mut(older).unwrap().pinned = true;
        store.note_mut(older).unwrap().updated = 1;
        store.note_mut(newer).unwrap().body = "contains needle".into();
        let titles: Vec<&str> = store.ordered_notes("").iter().map(|note| note.title.as_str()).collect();
        assert_eq!(titles, vec!["Older", "Newer"]);
        assert_eq!(store.ordered_notes("needle").len(), 1);
    }

    #[test]
    fn status_and_priority_parse_and_cycle() {
        assert_eq!(Status::parse("In Progress"), Some(Status::InProgress));
        assert_eq!(Status::Cancelled.next(), Status::Backlog);
        assert_eq!(Priority::parse("URGENT"), Some(Priority::Urgent));
        assert_eq!(Priority::Urgent.next(), Priority::None);
    }

    #[test]
    fn finished_thread_marks_only_its_open_todo_done() {
        let mut store = sample();
        store.get_mut(1).unwrap().thread_id = Some("t1".into());
        store.get_mut(1).unwrap().status = Status::InProgress;
        assert!(!store.finish_linked("other"));
        assert!(store.finish_linked("t1"));
        assert_eq!(store.get(1).unwrap().status, Status::Done);
        assert_eq!(store.get(2).unwrap().status, Status::Todo);
        assert!(!store.finish_linked("t1"));
    }

    #[test]
    fn dates_are_checked() {
        assert!(is_valid_date("2026-12-06"));
        assert!(!is_valid_date("tomorrow"));
        assert_eq!(days_until(&date_in_days(3)), Some(3));
        assert_eq!(days_until("nope"), None);
    }

    #[test]
    fn key_is_file_name_safe() {
        assert!(!project_key("F:/work/Mirai").contains(['/', '\\', ':']));
        assert_eq!(project_key("F:/work/Mirai"), project_key("f:\\work\\mirai\\"));
        assert_eq!(id_prefix("F:/work/mirai"), "MIR");
    }
}
