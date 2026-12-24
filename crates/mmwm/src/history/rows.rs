//! Which rows History lists: filtered, newest first, with a heading per day; and the search in a thread's words.

use std::collections::HashMap;

use agent::thread::{ChatItem, Thread};

use crate::data::ages::day_label;
use crate::data::projects::ThreadRowData;
use crate::data::snapshot::Snapshot;
use crate::data::thread_status::RowPhase;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HistoryFilter {
    All,
    Working,
    NeedsYou,
    Done,
    Archived,
}

impl HistoryFilter {
    pub const EACH: [(Self, &'static str); 5] = [(Self::All, "All"), (Self::Working, "Working"), (Self::NeedsYou, "Needs you"), (Self::Done, "Done"), (Self::Archived, "Archived")];

    fn keeps(self, phase: RowPhase, archived: bool) -> bool {
        match self {
            Self::All => true,
            Self::Archived => archived,
            Self::Working => !archived && phase == RowPhase::Working,
            Self::NeedsYou => !archived && phase.needs_a_word(),
            Self::Done => !archived && matches!(phase, RowPhase::Done | RowPhase::New),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum HistoryRow {
    Day(String),
    Thread {
        row: ThreadRowData,
        archived: bool,
        /// The line where the searched words were found.
        found: Option<String>,
    },
}

/// `query` is trimmed and lowercase. `found` holds the threads whose messages match it.
pub fn history_rows(snapshot: &Snapshot, filter: HistoryFilter, project: Option<&str>, query: &str, found: &HashMap<String, String>) -> Vec<HistoryRow> {
    let open = snapshot.threads().map(|row| (row, false));
    let archived = snapshot.archived_threads().map(|row| (row, true));
    let mut kept: Vec<(&ThreadRowData, bool)> = open
        .chain(archived)
        .filter(|(row, archived)| filter.keeps(row.phase, *archived))
        .filter(|(row, _)| project.is_none_or(|name| row.project_name == name))
        .filter(|(row, _)| query.is_empty() || row.title.to_lowercase().contains(query) || found.contains_key(&row.id))
        .collect();
    kept.sort_by(|left, right| right.0.updated_unix.cmp(&left.0.updated_unix));
    let mut rows = Vec::with_capacity(kept.len() + 8);
    let mut last_day = String::new();
    for (row, archived) in kept {
        let day = day_label(row.updated_unix);
        if day != last_day {
            rows.push(HistoryRow::Day(day.clone()));
            last_day = day;
        }
        rows.push(HistoryRow::Thread { row: row.clone(), archived, found: found.get(&row.id).cloned() });
    }
    rows
}

/// The first line of the thread's messages with `query` (lowercase) in it, shortened.
pub fn thread_match(thread: &Thread, query: &str) -> Option<String> {
    let texts = thread.items.iter().filter_map(|item| match item {
        ChatItem::User(text) | ChatItem::Agent(text) | ChatItem::Plan(text) | ChatItem::Error(text) | ChatItem::Compacted(text) | ChatItem::Cached { text, .. } => Some(text),
        _ => None,
    });
    texts.flat_map(|text| text.lines()).find_map(|line| line_around(line, query))
}

/// The line, starting a little before the words when they are far in.
fn line_around(line: &str, query: &str) -> Option<String> {
    const BEFORE: usize = 24;
    const SHOWN: usize = 140;
    let lower = line.to_lowercase();
    let at = lower[..lower.find(query)?].chars().count();
    let start = if at > BEFORE * 2 { at - BEFORE } else { 0 };
    let part: String = line.trim_end().chars().skip(start).take(SHOWN).collect();
    Some(if start > 0 { format!("…{part}") } else { part.trim_start().to_string() })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::projects::ProjectData;

    fn row(id: &str, title: &str, updated_unix: u64) -> ThreadRowData {
        ThreadRowData { id: id.into(), title: title.into(), project_name: "mirai".into(), updated_unix, ..ThreadRowData::default() }
    }

    fn ids(rows: &[HistoryRow]) -> Vec<&str> {
        rows.iter()
            .filter_map(|row| match row {
                HistoryRow::Thread { row, .. } => Some(row.id.as_str()),
                HistoryRow::Day(_) => None,
            })
            .collect()
    }

    #[::core::prelude::v1::test]
    fn search_finds_titles_and_words_said() {
        let snapshot = Snapshot {
            projects: vec![ProjectData { name: "mirai".into(), threads: vec![row("a", "Tabs", 10), row("b", "Release", 20)], ..Default::default() }],
            archived: vec![ProjectData { name: "mirai".into(), threads: vec![row("c", "Old tabs", 5)], ..Default::default() }],
            ..Snapshot::default()
        };
        let nothing = HashMap::new();
        assert_eq!(ids(&history_rows(&snapshot, HistoryFilter::All, None, "", &nothing)), ["b", "a", "c"]);
        assert_eq!(ids(&history_rows(&snapshot, HistoryFilter::All, None, "tabs", &nothing)), ["a", "c"]);
        assert_eq!(ids(&history_rows(&snapshot, HistoryFilter::Archived, None, "", &nothing)), ["c"]);
        let said = HashMap::from([("b".to_string(), "the tabs moved".to_string())]);
        assert_eq!(ids(&history_rows(&snapshot, HistoryFilter::All, None, "tabs", &said)), ["b", "a", "c"]);
    }

    #[::core::prelude::v1::test]
    fn a_found_line_starts_near_the_words() {
        assert_eq!(line_around("  Fix the Tabs now", "tabs").as_deref(), Some("Fix the Tabs now"));
        assert!(line_around(&format!("{} needle", "é".repeat(90)), "needle").unwrap().starts_with('…'));
        assert_eq!(line_around("nothing", "tabs"), None);
    }
}
