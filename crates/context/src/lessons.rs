//! Project lessons: short one-line notes kept per project in `~/.mirai/projects/<key>/lessons.json`.
//! The best few go at the top of a new thread's first message.

use crate::repo_cache::project_key;
use crate::tokens::estimate;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

pub const MAX_LESSON_LINES: usize = 10;
pub const MAX_LESSON_TOKENS: usize = 400;
const MAX_LINE_CHARS: usize = 240;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Lesson {
    pub id: String,
    pub text: String,
    #[serde(default)]
    pub source_thread: String,
    /// Unix seconds.
    pub created: u64,
    #[serde(default)]
    pub uses: u32,
    #[serde(default)]
    pub pinned: bool,
}

pub fn lessons_file(project_root: &Path) -> PathBuf {
    paths::mirai_dir().join("projects").join(project_key(project_root)).join("lessons.json")
}

pub fn load(project_root: &Path) -> Vec<Lesson> {
    std::fs::read_to_string(lessons_file(project_root)).ok().and_then(|text| serde_json::from_str(&text).ok()).unwrap_or_default()
}

pub fn save(project_root: &Path, lessons: &[Lesson]) {
    let file = lessons_file(project_root);
    let Some(folder) = file.parent() else { return };
    let Ok(text) = serde_json::to_string_pretty(lessons) else { return };
    let temporary = file.with_extension("json.tmp");
    if std::fs::create_dir_all(folder).is_ok() && std::fs::write(&temporary, text).is_ok() {
        let _ = std::fs::rename(&temporary, &file);
    }
}

/// One line, spaces collapsed, cut at a sensible length.
pub fn one_line(text: &str) -> String {
    let joined = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if joined.chars().count() <= MAX_LINE_CHARS {
        return joined;
    }
    let cut: String = joined.chars().take(MAX_LINE_CHARS - 1).collect();
    format!("{cut}…")
}

fn now_seconds() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|elapsed| elapsed.as_secs()).unwrap_or(0)
}

fn new_id(lessons: &[Lesson]) -> String {
    let mut number = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|elapsed| elapsed.as_millis() as u64).unwrap_or(0);
    while lessons.iter().any(|lesson| lesson.id == format!("l{number:x}")) {
        number += 1;
    }
    format!("l{number:x}")
}

/// Adds a lesson. A lesson with the same text already there is left alone (returns None).
pub fn add(project_root: &Path, text: &str, source_thread: &str) -> Option<Lesson> {
    let text = one_line(text);
    if text.is_empty() {
        return None;
    }
    let mut lessons = load(project_root);
    if lessons.iter().any(|lesson| lesson.text.eq_ignore_ascii_case(&text)) {
        return None;
    }
    let lesson = Lesson { id: new_id(&lessons), text, source_thread: source_thread.to_string(), created: now_seconds(), uses: 0, pinned: false };
    lessons.push(lesson.clone());
    save(project_root, &lessons);
    Some(lesson)
}

pub fn edit(project_root: &Path, id: &str, text: &str) {
    let text = one_line(text);
    update(project_root, id, |lesson| {
        if !text.is_empty() {
            lesson.text = text;
        }
    });
}

pub fn set_pinned(project_root: &Path, id: &str, pinned: bool) {
    update(project_root, id, |lesson| lesson.pinned = pinned);
}

pub fn delete(project_root: &Path, id: &str) {
    let mut lessons = load(project_root);
    lessons.retain(|lesson| lesson.id != id);
    save(project_root, &lessons);
}

pub fn mark_used(project_root: &Path, ids: &[String]) {
    let mut lessons = load(project_root);
    for lesson in lessons.iter_mut().filter(|lesson| ids.contains(&lesson.id)) {
        lesson.uses += 1;
    }
    save(project_root, &lessons);
}

fn update(project_root: &Path, id: &str, change: impl FnOnce(&mut Lesson)) {
    let mut lessons = load(project_root);
    if let Some(lesson) = lessons.iter_mut().find(|lesson| lesson.id == id) {
        change(lesson);
        save(project_root, &lessons);
    }
}

/// Pinned first, then most used, then newest.
pub fn ranked(lessons: &[Lesson]) -> Vec<&Lesson> {
    let mut list: Vec<&Lesson> = lessons.iter().collect();
    list.sort_by(|first, second| second.pinned.cmp(&first.pinned).then(second.uses.cmp(&first.uses)).then(second.created.cmp(&first.created)));
    list
}

/// The top lessons that fit `max_lines` lines and `max_tokens` tokens. The first lesson always goes in.
pub fn pick_within_budget(lessons: &[Lesson], max_lines: usize, max_tokens: usize) -> Vec<Lesson> {
    let mut picked: Vec<Lesson> = Vec::new();
    let mut used_tokens = 0;
    for lesson in ranked(lessons) {
        let cost = estimate(&lesson.text) + 1;
        if picked.len() >= max_lines || (!picked.is_empty() && used_tokens + cost > max_tokens) {
            break;
        }
        used_tokens += cost;
        picked.push(lesson.clone());
    }
    picked
}

/// The block that starts a thread's first message. Empty when there is nothing to say.
pub fn block_for(picked: &[Lesson]) -> String {
    if picked.is_empty() {
        return String::new();
    }
    let lines: Vec<String> = picked.iter().map(|lesson| format!("- {}", lesson.text)).collect();
    format!("Project lessons:\n{}\n\n---\n\n", lines.join("\n"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lesson(id: &str, text: &str, uses: u32, pinned: bool, created: u64) -> Lesson {
        Lesson { id: id.into(), text: text.into(), source_thread: String::new(), created, uses, pinned }
    }

    #[test]
    fn pinned_first_then_most_used_then_newest() {
        let lessons = vec![lesson("a", "old unused", 0, false, 1), lesson("b", "often used", 5, false, 2), lesson("c", "pinned", 0, true, 3), lesson("d", "new unused", 0, false, 9)];
        let ids: Vec<&str> = ranked(&lessons).iter().map(|lesson| lesson.id.as_str()).collect();
        assert_eq!(ids, ["c", "b", "d", "a"]);
    }

    #[test]
    fn at_most_ten_lines_go_in() {
        let lessons: Vec<Lesson> = (0..25).map(|number| lesson(&number.to_string(), "short", 0, false, number)).collect();
        assert_eq!(pick_within_budget(&lessons, MAX_LESSON_LINES, MAX_LESSON_TOKENS).len(), 10);
    }

    #[test]
    fn token_budget_stops_the_list() {
        let long = "word ".repeat(200);
        let lessons: Vec<Lesson> = (0..10).map(|number| lesson(&number.to_string(), long.trim(), 0, false, number)).collect();
        let picked = pick_within_budget(&lessons, MAX_LESSON_LINES, MAX_LESSON_TOKENS);
        assert!(!picked.is_empty() && picked.len() < 10);
        assert!(picked.iter().map(|lesson| estimate(&lesson.text)).sum::<usize>() <= MAX_LESSON_TOKENS + 250);
    }

    #[test]
    fn the_first_lesson_goes_in_even_when_over_budget() {
        let lessons = vec![lesson("a", &"word ".repeat(500), 0, true, 1)];
        assert_eq!(pick_within_budget(&lessons, MAX_LESSON_LINES, 10).len(), 1);
    }

    #[test]
    fn block_lists_one_line_each_and_is_empty_without_lessons() {
        assert_eq!(block_for(&[]), "");
        let block = block_for(&[lesson("a", "Run php -l first", 0, false, 1), lesson("b", "Use utf8mb4", 0, false, 2)]);
        assert_eq!(block, "Project lessons:\n- Run php -l first\n- Use utf8mb4\n\n---\n\n");
    }

    #[test]
    fn text_becomes_one_short_line() {
        assert_eq!(one_line("  a\n  b\t c "), "a b c");
        let cut = one_line(&"x".repeat(500));
        assert_eq!(cut.chars().count(), MAX_LINE_CHARS);
        assert!(cut.ends_with('…'));
    }
}
