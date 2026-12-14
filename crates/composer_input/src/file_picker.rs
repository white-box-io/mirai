//! The `@` file picker above the message box: fuzzy search over the project's files,
//! and folder browsing once the typed text has a `/` or `\`. Ported from Point X4.

use std::path::Path;
use std::time::{Duration, Instant};

const SKIPPED_FOLDERS: [&str; 9] = [".git", "node_modules", "target", "vendor", "dist", "build", ".next", ".venv", "__pycache__"];
const MAX_FILES: usize = 60_000;
const MAX_SHOWN: usize = 8;
const REFRESH_AFTER: Duration = Duration::from_secs(10);

#[derive(Debug, Clone, PartialEq)]
pub struct Suggestion {
    /// Relative to the project folder, `\` separated; folders end with `\`.
    pub path: String,
    pub is_folder: bool,
}

#[derive(Default)]
pub struct FilePicker {
    folder: String,
    files: Vec<String>,
    listed_at: Option<Instant>,
    listing: bool,
}

/// The text after `@` when the last word being typed is an `@` mention.
pub fn active_query(input: &str) -> Option<&str> {
    let start = mention_start(input)?;
    let query = &input[start + 1..];
    Some(query.strip_prefix('"').unwrap_or(query))
}

/// Byte position of the `@` that starts the mention being typed. A quoted mention
/// (`@"my docs\`) may contain spaces until its closing quote.
fn mention_start(input: &str) -> Option<usize> {
    if let Some(position) = input.rfind("@\"") {
        let at_word_start = input[..position].chars().next_back().is_none_or(char::is_whitespace);
        if at_word_start && !input[position + 2..].contains('"') {
            return Some(position);
        }
    }
    if input.ends_with(char::is_whitespace) {
        return None;
    }
    let word_start = input.rfind(char::is_whitespace).map(|position| position + 1).unwrap_or(0);
    input[word_start..].starts_with('@').then_some(word_start)
}

/// The input with its last `@word` replaced by the chosen path. Files end the mention
/// (quoted when the path has spaces); folders stay open so browsing can go on.
pub fn input_with_choice(input: &str, choice: &Suggestion) -> String {
    let word_start = mention_start(input).unwrap_or_else(|| input.rfind(char::is_whitespace).map(|position| position + 1).unwrap_or(0));
    let mention = match (choice.is_folder, choice.path.contains(' ')) {
        (true, true) => format!("@\"{}", choice.path),
        (true, false) => format!("@{}", choice.path),
        (false, true) => format!("@\"{}\" ", choice.path),
        (false, false) => format!("@{} ", choice.path),
    };
    format!("{}{mention}", &input[..word_start])
}

impl FilePicker {
    pub fn suggestions(&mut self, project_folder: &str, query: &str) -> Vec<Suggestion> {
        if query.is_empty() || query.contains(['/', '\\']) {
            return browse(project_folder, query);
        }
        let query = query.to_lowercase();
        let mut scored: Vec<(i64, &String)> = self.files.iter().filter_map(|file| fuzzy_score(file, &query).map(|score| (score, file))).collect();
        scored.sort_by(|first, second| second.0.cmp(&first.0).then(first.1.len().cmp(&second.1.len())));
        scored.into_iter().take(MAX_SHOWN).map(|(_, file)| Suggestion { path: file.clone(), is_folder: false }).collect()
    }

    /// True when the file list for this folder is stale and no listing runs yet; marks it as running.
    /// The caller lists on a background thread (`list_files`) and hands the result to `finish_listing`.
    pub fn start_listing(&mut self, project_folder: &str) -> bool {
        let fresh = self.listed_at.is_some_and(|listed_at| listed_at.elapsed() < REFRESH_AFTER);
        if self.listing || (fresh && self.folder == project_folder) {
            return false;
        }
        if self.folder != project_folder {
            self.files.clear();
        }
        self.listing = true;
        true
    }

    pub fn finish_listing(&mut self, project_folder: &str, files: Vec<String>) {
        self.folder = project_folder.to_string();
        self.files = files;
        self.listed_at = Some(Instant::now());
        self.listing = false;
    }
}

/// Project files for fuzzy search: respects .gitignore, skips heavy folders, stops at `MAX_FILES`.
/// Slow in big repos, so run it off the UI thread.
pub fn list_files(project_folder: &str) -> Vec<String> {
    let root = Path::new(project_folder);
    let walker = ignore::WalkBuilder::new(root)
        .hidden(false)
        .require_git(false)
        .filter_entry(|entry| entry.depth() == 0 || !is_skipped(&entry.file_name().to_string_lossy()))
        .build();
    let mut files = Vec::new();
    for entry in walker.flatten() {
        if files.len() >= MAX_FILES {
            break;
        }
        if !entry.file_type().is_some_and(|file_type| file_type.is_file()) {
            continue;
        }
        if let Ok(relative) = entry.path().strip_prefix(root) {
            files.push(relative.to_string_lossy().replace('/', "\\"));
        }
    }
    files
}

fn is_skipped(name: &str) -> bool {
    SKIPPED_FOLDERS.iter().any(|skipped| name.eq_ignore_ascii_case(skipped))
}

/// One folder level: `css\ba` lists `css\` entries whose name contains `ba`. Folders first.
fn browse(project_folder: &str, query: &str) -> Vec<Suggestion> {
    let query = query.replace('/', "\\");
    let (folder_part, filter) = match query.rfind('\\') {
        Some(position) => (query[..=position].to_string(), query[position + 1..].to_lowercase()),
        None => (String::new(), query.to_lowercase()),
    };
    let Ok(entries) = std::fs::read_dir(Path::new(project_folder).join(&folder_part)) else { return Vec::new() };
    let mut found: Vec<Suggestion> = entries
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name().to_string_lossy().into_owned();
            let is_folder = entry.file_type().ok()?.is_dir();
            let wanted = name.to_lowercase().contains(&filter) && !(is_folder && is_skipped(&name));
            wanted.then(|| Suggestion { path: format!("{folder_part}{name}{}", if is_folder { "\\" } else { "" }), is_folder })
        })
        .collect();
    found.sort_by(|first, second| second.is_folder.cmp(&first.is_folder).then(first.path.to_lowercase().cmp(&second.path.to_lowercase())));
    found.truncate(MAX_SHOWN);
    found
}

/// Letters of the query in order inside the path. Higher is better: a match in the
/// file name beats one spread over folders; letters next to each other score more.
fn fuzzy_score(path: &str, query: &str) -> Option<i64> {
    let lower = path.to_lowercase();
    let name_start = lower.rfind('\\').map(|position| position + 1).unwrap_or(0);
    if let Some(position) = lower[name_start..].find(query) {
        return Some(1000 - position as i64);
    }
    if lower.contains(query) {
        return Some(500);
    }
    let mut score = 0;
    let mut last_match: Option<usize> = None;
    let mut characters = lower.char_indices();
    for wanted in query.chars() {
        let (position, _) = characters.find(|(_, character)| *character == wanted)?;
        score += if last_match.is_some_and(|last| position == last + 1) { 5 } else { 1 };
        last_match = Some(position);
    }
    Some(score)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn query_is_the_last_at_word() {
        assert_eq!(active_query("fix @js/ap"), Some("js/ap"));
        assert_eq!(active_query("@"), Some(""));
        assert_eq!(active_query("fix @app.js "), None);
        assert_eq!(active_query("mail me@x"), None);
    }

    #[::core::prelude::v1::test]
    fn quoted_mention_may_contain_spaces() {
        assert_eq!(active_query(r#"fix @"my docs\su"#), Some(r"my docs\su"));
        assert_eq!(active_query(r#"fix @"my docs\a.txt" "#), None);
        let file = Suggestion { path: r"my docs\sub\a.txt".into(), is_folder: false };
        assert_eq!(input_with_choice(r#"fix @"my docs\su"#, &file), r#"fix @"my docs\sub\a.txt" "#);
    }

    #[::core::prelude::v1::test]
    fn choosing_replaces_the_mention() {
        let file = Suggestion { path: r"js\app.js".into(), is_folder: false };
        assert_eq!(input_with_choice("fix @ap", &file), r"fix @js\app.js ");
        let folder = Suggestion { path: r"my docs\".into(), is_folder: true };
        assert_eq!(input_with_choice("@my", &folder), r#"@"my docs\"#);
    }

    #[::core::prelude::v1::test]
    fn file_name_matches_rank_first() {
        let in_name = fuzzy_score(r"js\app.js", "app").unwrap();
        let spread = fuzzy_score(r"a\p\p.txt", "app").unwrap();
        assert!(in_name > spread);
        assert_eq!(fuzzy_score("index.html", "zzz"), None);
    }
}
