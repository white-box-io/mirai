//! Walking a project folder (respecting .gitignore) to find and replace text in its files.

use ignore::WalkBuilder;
use ignore::overrides::{Override, OverrideBuilder};
use regex::Regex;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use crate::text_search::{LineMatch, find_line_matches_until, replace_text_on};

pub const RESULT_CAP: usize = 2000;
const MAX_FILE_BYTES: u64 = 10 * 1024 * 1024;
const BINARY_CHECK_BYTES: usize = 8192;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileMatches {
    pub path: PathBuf,
    pub relative: String,
    pub lines: Vec<LineMatch>,
    pub match_count: usize,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SearchOutcome {
    pub files: Vec<FileMatches>,
    pub match_count: usize,
    pub capped: bool,
    /// Files not searched because they are too large or binary.
    pub skipped_files: usize,
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct ReplaceReport {
    pub changed_files: Vec<PathBuf>,
    pub replaced: usize,
    pub failed: Vec<String>,
}

/// Comma separated globs like `*.rs, src/**`. A folder name matches everything inside it.
/// Settings → Files: patterns every project search skips, besides the ones typed in the search box.
static SETTINGS_EXCLUDE: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());

pub fn set_settings_exclude(patterns: Vec<String>) {
    *SETTINGS_EXCLUDE.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = patterns;
}

fn settings_exclude() -> Vec<String> {
    SETTINGS_EXCLUDE.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).clone()
}

pub fn build_globs(root: &Path, include: &str, exclude: &str) -> Result<Override, String> {
    let mut builder = OverrideBuilder::new(root);
    for pattern in split_patterns(include) {
        add_pattern(&mut builder, &pattern, "")?;
    }
    let from_settings = settings_exclude().into_iter().map(|pattern| pattern.trim().trim_end_matches('/').to_string()).filter(|pattern| !pattern.is_empty());
    for pattern in split_patterns(exclude).into_iter().chain(from_settings) {
        add_pattern(&mut builder, &pattern, "!")?;
    }
    builder.build().map_err(|error| error.to_string())
}

fn split_patterns(list: &str) -> Vec<String> {
    list.split(',').map(|pattern| pattern.trim().trim_end_matches('/').to_string()).filter(|pattern| !pattern.is_empty()).collect()
}

fn add_pattern(builder: &mut OverrideBuilder, pattern: &str, prefix: &str) -> Result<(), String> {
    for glob in [pattern.to_string(), format!("{pattern}/**")] {
        builder.add(&format!("{prefix}{glob}")).map_err(|error| error.to_string())?;
    }
    Ok(())
}

fn walker(root: &Path, globs: Override) -> ignore::Walk {
    WalkBuilder::new(root)
        .hidden(false)
        .require_git(false)
        .overrides(globs)
        .filter_entry(|entry| entry.file_name() != ".git")
        .build()
}

enum FileRead {
    Text(String),
    /// Too large or binary (a NUL byte in the first 8 KB); a strict read also skips invalid UTF-8. Counted in the result.
    Skipped,
    Unreadable,
}

/// Searching may decode broken UTF-8 lossily. Replacing must not: writing the lossy text back would damage the file.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Decoding {
    Lossy,
    Strict,
}

fn read_text_file(path: &Path, decoding: Decoding) -> FileRead {
    let Ok(metadata) = std::fs::metadata(path) else { return FileRead::Unreadable };
    if metadata.len() > MAX_FILE_BYTES {
        return FileRead::Skipped;
    }
    let Ok(bytes) = std::fs::read(path) else { return FileRead::Unreadable };
    if bytes.iter().take(BINARY_CHECK_BYTES).any(|byte| *byte == 0) {
        return FileRead::Skipped;
    }
    match (String::from_utf8(bytes), decoding) {
        (Ok(text), _) => FileRead::Text(text),
        (Err(error), Decoding::Lossy) => FileRead::Text(String::from_utf8_lossy(error.as_bytes()).into_owned()),
        (Err(_), Decoding::Strict) => FileRead::Skipped,
    }
}

fn relative_name(root: &Path, path: &Path) -> String {
    path.strip_prefix(root).unwrap_or(path).to_string_lossy().replace('\\', "/")
}

/// Stops early when `cancel` turns true (the outcome is then thrown away) or after `cap` matches.
pub fn search_folder(root: &Path, regex: &Regex, globs: Override, cap: usize, cancel: &AtomicBool) -> SearchOutcome {
    let mut outcome = SearchOutcome::default();
    for entry in walker(root, globs).flatten() {
        if cancel.load(Ordering::Relaxed) {
            break;
        }
        if !entry.file_type().is_some_and(|kind| kind.is_file()) {
            continue;
        }
        let text = match read_text_file(entry.path(), Decoding::Lossy) {
            FileRead::Text(text) => text,
            FileRead::Skipped => {
                outcome.skipped_files += 1;
                continue;
            }
            FileRead::Unreadable => continue,
        };
        let Some(mut lines) = find_line_matches_until(&text, regex, || cancel.load(Ordering::Relaxed)) else { break };
        if lines.is_empty() {
            continue;
        }
        let room = cap - outcome.match_count;
        if room == 0 {
            outcome.capped = true;
            break;
        }
        let file_total: usize = lines.iter().map(|line| line.match_count).sum();
        if file_total > room {
            outcome.capped = true;
            keep_matches_within(&mut lines, room);
        }
        let match_count = lines.iter().map(|line| line.match_count).sum();
        outcome.match_count += match_count;
        outcome.files.push(FileMatches { path: entry.path().to_path_buf(), relative: relative_name(root, entry.path()), lines, match_count });
        if outcome.capped {
            break;
        }
    }
    outcome.files.sort_by(|first, second| first.relative.cmp(&second.relative));
    outcome
}

fn keep_matches_within(lines: &mut Vec<LineMatch>, room: usize) {
    let mut left = room;
    lines.retain_mut(|line| {
        if left == 0 {
            return false;
        }
        if line.match_count > left {
            line.match_count = left;
            line.ranges.truncate(left);
        }
        left -= line.match_count;
        true
    });
}

#[cfg(test)]
pub fn replace_in_files(paths: &[PathBuf], regex: &Regex, replacement: &str, expand_groups: bool) -> ReplaceReport {
    replace_in_files_on(paths, regex, replacement, expand_groups, None)
}

/// With `only_line`, just that 1-based line of each file is rewritten.
pub fn replace_in_files_on(paths: &[PathBuf], regex: &Regex, replacement: &str, expand_groups: bool, only_line: Option<usize>) -> ReplaceReport {
    let mut report = ReplaceReport::default();
    for path in paths {
        let FileRead::Text(text) = read_text_file(path, Decoding::Strict) else {
            report.failed.push(format!("{}: cannot read", path.display()));
            continue;
        };
        let (updated, count) = replace_text_on(&text, regex, replacement, expand_groups, only_line);
        if count == 0 {
            continue;
        }
        match crate::atomic_write::write_atomic(path, updated.as_bytes()) {
            Ok(()) => {
                report.replaced += count;
                report.changed_files.push(path.clone());
            }
            Err(error) => report.failed.push(format!("{}: {error}", path.display())),
        }
    }
    report
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::text_search::{SearchOptions, build_regex};

    fn scratch_project(name: &str) -> PathBuf {
        let folder = std::env::temp_dir().join(format!("mirai-search-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(folder.join("src")).unwrap();
        std::fs::create_dir_all(folder.join("target")).unwrap();
        std::fs::write(folder.join(".gitignore"), "target/\n").unwrap();
        std::fs::write(folder.join("src/a.rs"), "let needle = 1;\nlet other = 2;\n").unwrap();
        std::fs::write(folder.join("src/b.txt"), "needle needle\n").unwrap();
        std::fs::write(folder.join("target/c.rs"), "needle\n").unwrap();
        std::fs::write(folder.join("image.bin"), b"needle\0\0").unwrap();
        folder
    }

    fn run(folder: &Path, include: &str, exclude: &str, cap: usize) -> SearchOutcome {
        let regex = build_regex("needle", SearchOptions::default()).unwrap();
        let globs = build_globs(folder, include, exclude).unwrap();
        search_folder(folder, &regex, globs, cap, &AtomicBool::new(false))
    }

    fn names(outcome: &SearchOutcome) -> Vec<&str> {
        outcome.files.iter().map(|file| file.relative.as_str()).collect()
    }

    #[test]
    fn respects_gitignore_and_skips_binary_files() {
        let folder = scratch_project("ignore");
        assert_eq!(names(&run(&folder, "", "", RESULT_CAP)), vec!["src/a.rs", "src/b.txt"]);
    }

    #[test]
    fn include_and_exclude_globs_narrow_the_files() {
        let folder = scratch_project("globs");
        assert_eq!(names(&run(&folder, "*.rs", "", RESULT_CAP)), vec!["src/a.rs"]);
        assert_eq!(names(&run(&folder, "src", "*.txt", RESULT_CAP)), vec!["src/a.rs"]);
    }

    #[test]
    fn binary_and_oversized_files_are_counted_as_skipped() {
        let folder = scratch_project("skipped");
        std::fs::write(folder.join("big.txt"), vec![b'a'; MAX_FILE_BYTES as usize + 1]).unwrap();
        assert_eq!(run(&folder, "", "", RESULT_CAP).skipped_files, 2);
    }

    #[::core::prelude::v1::test]
    fn search_decodes_invalid_utf8_lossily_but_replace_skips_it() {
        let folder = scratch_project("lossy");
        let latin = folder.join("latin.txt");
        std::fs::write(&latin, b"needle caf\xE9\n").unwrap();
        assert!(names(&run(&folder, "", "", RESULT_CAP)).contains(&"latin.txt"));
        let regex = build_regex("needle", SearchOptions::default()).unwrap();
        let report = replace_in_files(&[latin], &regex, "pin", false);
        assert_eq!(report.failed.len(), 1);
    }

    #[test]
    fn replace_leaves_no_temp_file_behind() {
        let folder = scratch_project("replace-temp");
        let regex = build_regex("needle", SearchOptions::default()).unwrap();
        replace_in_files(&[folder.join("src/a.rs")], &regex, "pin", false);
        assert!(!folder.join("src/a.rs.mirai-tmp").exists());
    }

    #[test]
    fn caps_the_match_count_and_says_so() {
        let folder = scratch_project("cap");
        let outcome = run(&folder, "", "", 2);
        assert!(outcome.capped);
        assert_eq!(outcome.match_count, 2);
    }

    #[test]
    fn a_cancelled_search_stops_before_reading_files() {
        let folder = scratch_project("cancel");
        let regex = build_regex("needle", SearchOptions::default()).unwrap();
        let globs = build_globs(&folder, "", "").unwrap();
        let outcome = search_folder(&folder, &regex, globs, RESULT_CAP, &AtomicBool::new(true));
        assert!(outcome.files.is_empty());
    }

    #[test]
    fn replace_rewrites_files_and_reports_counts() {
        let folder = scratch_project("replace");
        let regex = build_regex("needle", SearchOptions::default()).unwrap();
        let report = replace_in_files(&[folder.join("src/a.rs"), folder.join("src/b.txt")], &regex, "pin", false);
        assert_eq!(report.replaced, 3);
        assert_eq!(report.changed_files.len(), 2);
        assert_eq!(std::fs::read_to_string(folder.join("src/b.txt")).unwrap(), "pin pin\n");
    }

    #[test]
    fn invalid_glob_is_an_error() {
        assert!(build_globs(Path::new("."), "[", "").is_err());
    }
}
