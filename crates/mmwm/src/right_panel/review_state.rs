//! What the Review tab keeps between frames: the file text for line numbers and the git facts, both read in
//! the background (never while drawing), the line a note is being written on, and the last Commit/PR result.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use git_panel::thread_ship::{self, RepoFacts};
use gpui_kit::component::input::InputState;
use gpui_kit::*;

use crate::MmwmWindow;

/// Git facts older than this are read again when the tab draws.
const FACTS_FRESH_FOR: Duration = Duration::from_secs(8);

/// A file on disk, and the size of its diff when it was read: a new edit reads it again.
pub type FileKey = (PathBuf, usize);

/// A line picked for a note: file, line number, the line's text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NoteTarget {
    pub path: String,
    pub line: usize,
    pub excerpt: String,
}

pub struct ReviewState {
    pub line_note: Entity<InputState>,
    pub commit_message: Entity<InputState>,
    pub noting: Option<NoteTarget>,
    /// (file on disk and the diff's size when read, its text) for the shown diff's line numbers.
    file_text: Option<(FileKey, Option<String>)>,
    file_loading: Option<FileKey>,
    /// (folder, read at, facts).
    facts: Option<(String, Instant, RepoFacts)>,
    facts_loading: Option<String>,
    /// "Committing", "Pushing"... while a git step runs.
    pub busy: Option<&'static str>,
    pub result: Option<Result<String, String>>,
}

impl ReviewState {
    pub fn new(window: &mut Window, cx: &mut App) -> Self {
        Self {
            line_note: cx.new(|cx| InputState::new(window, cx).placeholder("Note on this line, for the worker")),
            commit_message: cx.new(|cx| InputState::new(window, cx).placeholder("Commit message")),
            noting: None,
            file_text: None,
            file_loading: None,
            facts: None,
            facts_loading: None,
            busy: None,
            result: None,
        }
    }

    /// The text read for `path`, when it is the file read last.
    pub fn file_text(&self, key: &FileKey) -> Option<&str> {
        self.file_text.as_ref().filter(|(read, _)| read == key).and_then(|(_, text)| text.as_deref())
    }

    pub fn facts(&self, folder: &str) -> Option<&RepoFacts> {
        self.facts.as_ref().filter(|(read, _, _)| read == folder).map(|(_, _, facts)| facts)
    }

    /// After Commit or Push the facts are read again on the next draw.
    pub fn forget_facts(&mut self) {
        self.facts = None;
    }

    /// Another thread: no note target, no old result.
    pub fn reset(&mut self) {
        self.noting = None;
        self.result = None;
        self.file_text = None;
    }
}

impl MmwmWindow {
    /// Starts a background read of the file and the git facts when they are missing or old. Called while drawing.
    pub(super) fn load_review_facts(&mut self, folder: &str, file: Option<FileKey>, cx: &mut Context<Self>) {
        let review = &mut self.review;
        let facts_stale = review.facts.as_ref().is_none_or(|(read, at, _)| read != folder || at.elapsed() > FACTS_FRESH_FOR);
        if facts_stale && review.facts_loading.as_deref() != Some(folder) {
            review.facts_loading = Some(folder.to_string());
            let folder = folder.to_string();
            cx.spawn(async move |this, cx| {
                let read_folder = folder.clone();
                let facts = cx.background_executor().spawn(async move { thread_ship::repo_facts(std::path::Path::new(&read_folder)) }).await;
                let _ = this.update(cx, |this, cx| {
                    this.review.facts_loading = None;
                    this.review.facts = Some((folder, Instant::now(), facts));
                    cx.notify();
                });
            })
            .detach();
        }
        let Some(file) = file else { return };
        let have = review.file_text.as_ref().is_some_and(|(read, _)| *read == file);
        if !have && review.file_loading.as_ref() != Some(&file) {
            review.file_loading = Some(file.clone());
            cx.spawn(async move |this, cx| {
                let path = file.0.clone();
                let text = cx.background_executor().spawn(async move { std::fs::read_to_string(&path).ok() }).await;
                let _ = this.update(cx, |this, cx| {
                    this.review.file_loading = None;
                    this.review.file_text = Some((file, text));
                    cx.notify();
                });
            })
            .detach();
        }
    }

}
