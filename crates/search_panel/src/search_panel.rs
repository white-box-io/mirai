//! Search and replace across a project folder, with results grouped by file.

mod atomic_write;
mod folder_search;
pub use folder_search::set_settings_exclude;
mod results_view;
mod search_inputs;
mod text_search;

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::dialog::{DialogAction, DialogClose, DialogFooter};
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::component::{Sizable as _, WindowExt as _, h_flex, v_flex};
use gpui_kit::*;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use folder_search::{FileMatches, RESULT_CAP, SearchOutcome};
use text_search::SearchOptions;

const TYPING_PAUSE: Duration = Duration::from_millis(250);

#[derive(Clone)]
pub enum SearchPanelEvent {
    OpenAt { path: PathBuf, line: usize },
    Notice(String),
    /// Files rewritten on disk, so open editors can reload them.
    Replaced(Vec<PathBuf>),
    /// The results as an editable tab: the query, and each file with its project-relative name and matching lines.
    OpenInEditor { query: String, files: Vec<(PathBuf, String, Vec<usize>)> },
}

pub struct SearchPanel {
    root: Option<PathBuf>,
    query: Entity<InputState>,
    replacement: Entity<InputState>,
    include: Entity<InputState>,
    exclude: Entity<InputState>,
    options: SearchOptions,
    show_replace: bool,
    show_filters: bool,
    /// The last finished search; it stays on screen while the next one runs.
    outcome: Option<SearchOutcome>,
    searching: bool,
    error: Option<String>,
    collapsed: HashSet<PathBuf>,
    scroll: UniformListScrollHandle,
    generation: u64,
    cancel: Arc<AtomicBool>,
    search_task: Option<Task<()>>,
    replace_task: Option<Task<()>>,
    is_unsaved: Option<Box<dyn Fn(&Path, &App) -> bool>>,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<SearchPanelEvent> for SearchPanel {}

impl SearchPanel {
    pub fn new(root: Option<PathBuf>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let query = cx.new(|cx| InputState::new(window, cx).placeholder("Search"));
        let replacement = cx.new(|cx| InputState::new(window, cx).placeholder("Replace"));
        let include = cx.new(|cx| InputState::new(window, cx).placeholder("Files to include: *.rs, src"));
        let exclude = cx.new(|cx| InputState::new(window, cx).placeholder("Files to exclude: *.min.js, dist"));
        let mut subscriptions = Vec::new();
        for input in [&query, &include, &exclude] {
            subscriptions.push(cx.subscribe(input, |this, _, event: &InputEvent, cx| match event {
                InputEvent::Change => this.search_after_pause(cx),
                InputEvent::PressEnter { .. } => this.search_now(cx),
                _ => {}
            }));
        }
        Self {
            root: root.filter(|folder| folder.is_dir()),
            query,
            replacement,
            include,
            exclude,
            options: SearchOptions::default(),
            show_replace: false,
            show_filters: false,
            outcome: None,
            searching: false,
            error: None,
            collapsed: HashSet::new(),
            scroll: UniformListScrollHandle::new(),
            generation: 0,
            cancel: Arc::new(AtomicBool::new(false)),
            search_task: None,
            replace_task: None,
            is_unsaved: None,
            _subscriptions: subscriptions,
        }
    }

    /// Files with unsaved edits in an editor are left alone by Replace all.
    pub fn set_unsaved_probe(&mut self, probe: impl Fn(&Path, &App) -> bool + 'static) {
        self.is_unsaved = Some(Box::new(probe));
    }

    pub fn set_root(&mut self, root: impl Into<PathBuf>, cx: &mut Context<Self>) {
        let root: PathBuf = root.into();
        if self.root.as_deref() == Some(root.as_path()) {
            return;
        }
        self.root = Some(root).filter(|folder| folder.is_dir());
        self.search_now(cx);
    }

    /// Opens the replace row and focuses the search box.
    pub fn show_replace_and_focus(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.show_replace = true;
        self.focus_query(window, cx);
        cx.notify();
    }

    pub fn focus_query(&self, window: &mut Window, cx: &mut App) {
        self.query.read(cx).focus_handle(cx).focus(window, cx);
    }

    /// Runs the current search again, for example after a file was saved.
    pub fn refresh(&mut self, cx: &mut Context<Self>) {
        if self.outcome.is_some() {
            self.search_now(cx);
        }
    }

    fn search_after_pause(&mut self, cx: &mut Context<Self>) {
        if self.replace_task.is_some() {
            return;
        }
        self.cancel_running_search();
        self.searching = true;
        let generation = self.generation;
        self.search_task = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(TYPING_PAUSE).await;
            let _ = this.update(cx, |panel, cx| {
                if panel.generation == generation {
                    panel.search_now(cx);
                }
            });
        }));
        cx.notify();
    }

    fn cancel_running_search(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
        self.cancel = Arc::new(AtomicBool::new(false));
        self.generation += 1;
        self.search_task = None;
    }

    fn search_now(&mut self, cx: &mut Context<Self>) {
        if self.replace_task.is_some() {
            return;
        }
        self.cancel_running_search();
        let query = self.query.read(cx).value().to_string();
        self.error = None;
        let Some(root) = self.root.clone().filter(|_| !query.is_empty()) else {
            self.outcome = None;
            self.searching = false;
            cx.notify();
            return;
        };
        let (include, exclude) = (self.include.read(cx).value().to_string(), self.exclude.read(cx).value().to_string());
        let (regex, globs) = match (text_search::build_regex(&query, self.options), folder_search::build_globs(&root, &include, &exclude)) {
            (Ok(regex), Ok(globs)) => (regex, globs),
            (Err(message), _) | (_, Err(message)) => {
                self.error = Some(message.lines().last().unwrap_or("Invalid search").trim().to_string());
                self.outcome = None;
                self.searching = false;
                cx.notify();
                return;
            }
        };
        self.searching = true;
        let (generation, cancel) = (self.generation, self.cancel.clone());
        self.search_task = Some(cx.spawn(async move |this, cx| {
            let outcome = cx.background_executor().spawn(async move { folder_search::search_folder(&root, &regex, globs, RESULT_CAP, &cancel) }).await;
            let _ = this.update(cx, |panel, cx| {
                if panel.generation == generation {
                    panel.outcome = Some(outcome);
                    panel.searching = false;
                    cx.notify();
                }
            });
        }));
        cx.notify();
    }

    fn toggle_option(&mut self, change: impl FnOnce(&mut SearchOptions), cx: &mut Context<Self>) {
        if self.replace_task.is_some() {
            return;
        }
        change(&mut self.options);
        self.search_now(cx);
    }

    fn toggle_file(&mut self, path: &Path, cx: &mut Context<Self>) {
        if !self.collapsed.remove(path) {
            self.collapsed.insert(path.to_path_buf());
        }
        cx.notify();
    }

    fn ask_replace_all(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(outcome) = self.outcome.as_ref().filter(|outcome| outcome.match_count > 0 && !self.searching && self.replace_task.is_none()) else { return };
        if outcome.capped {
            cx.emit(SearchPanelEvent::Notice(format!("Too many matches (over {RESULT_CAP}). Narrow the search before replacing.")));
            return;
        }
        let detail = format!("Replace {} in {}? This rewrites the files on disk.", count_label(outcome.match_count, "match", "matches"), count_label(outcome.files.len(), "file", "files"));
        let panel = cx.entity();
        window.open_dialog(cx, move |dialog, _, cx| {
            let panel = panel.clone();
            dialog
                .title("Replace all")
                .child(v_flex().gap_2().child(div().text_size(ui::kit::tokens::text_ui(cx)).text_color(theme::palette(cx).text_soft).child(detail.clone())))
                .footer(
                    DialogFooter::new()
                        .child(DialogClose::new().child(Button::new("search-replace-cancel").label("Cancel").ghost().h(px(28.))))
                        .child(DialogAction::new().child(Button::new("search-replace-ok").label("Replace all").danger().h(px(28.)))),
                )
                .on_ok(move |_, _, cx| {
                    panel.update(cx, |panel, cx| panel.replace_all(cx));
                    true
                })
        });
    }

    fn replace_all(&mut self, cx: &mut Context<Self>) {
        let query = self.query.read(cx).value().to_string();
        let Ok(regex) = text_search::build_regex(&query, self.options) else { return };
        let Some(outcome) = self.outcome.as_ref() else { return };
        let (unsaved, paths): (Vec<&FileMatches>, Vec<&FileMatches>) = outcome.files.iter().partition(|file| self.is_unsaved.as_ref().is_some_and(|probe| probe(&file.path, cx)));
        let skipped = unsaved.len();
        let paths: Vec<PathBuf> = paths.into_iter().map(|file| file.path.clone()).collect();
        let replacement = self.replacement.read(cx).value().to_string();
        if self.outcome.as_ref().is_some_and(|outcome| outcome.capped) {
            return;
        }
        self.run_replace(paths, None, regex, replacement, skipped, cx);
    }

    /// Replaces the matches of one file (`line` None) or of one line of it.
    pub(crate) fn replace_in_file(&mut self, path: PathBuf, line: Option<usize>, cx: &mut Context<Self>) {
        let query = self.query.read(cx).value().to_string();
        let Ok(regex) = text_search::build_regex(&query, self.options) else { return };
        if self.is_unsaved.as_ref().is_some_and(|probe| probe(&path, cx)) {
            cx.emit(SearchPanelEvent::Notice("That file has unsaved edits. Save it first.".to_string()));
            return;
        }
        let replacement = self.replacement.read(cx).value().to_string();
        self.run_replace(vec![path], line, regex, replacement, 0, cx);
    }

    fn run_replace(&mut self, paths: Vec<PathBuf>, only_line: Option<usize>, regex: regex::Regex, replacement: String, skipped: usize, cx: &mut Context<Self>) {
        if self.replace_task.is_some() {
            return;
        }
        let expand_groups = self.options.regex;
        self.cancel_running_search();
        self.searching = true;
        self.replace_task = Some(cx.spawn(async move |this, cx| {
            let report = cx.background_executor().spawn(async move { folder_search::replace_in_files_on(&paths, &regex, &replacement, expand_groups, only_line) }).await;
            let _ = this.update(cx, |panel, cx| {
                panel.replace_task = None;
                cx.emit(SearchPanelEvent::Notice(replace_summary(&report, skipped)));
                cx.emit(SearchPanelEvent::Replaced(report.changed_files));
                panel.search_now(cx);
            });
        }));
        cx.notify();
    }
}

fn count_label(count: usize, one: &str, many: &str) -> String {
    format!("{count} {}", if count == 1 { one } else { many })
}

fn replace_summary(report: &folder_search::ReplaceReport, skipped_unsaved: usize) -> String {
    let mut summary = format!("Replaced {} in {}", count_label(report.replaced, "match", "matches"), count_label(report.changed_files.len(), "file", "files"));
    if skipped_unsaved > 0 {
        summary.push_str(&format!("; skipped {} with unsaved edits", count_label(skipped_unsaved, "file", "files")));
    }
    if let Some(first_failure) = report.failed.first() {
        summary.push_str(&format!("; failed: {first_failure}"));
    }
    summary
}

impl SearchPanel {
    fn open_in_editor(&mut self, cx: &mut Context<Self>) {
        let Some(outcome) = self.outcome.as_ref().filter(|outcome| outcome.match_count > 0) else { return };
        let query = self.query.read(cx).value().to_string();
        let files = outcome.files.iter().map(|file| (file.path.clone(), file.relative.clone(), file.lines.iter().map(|line| line.line_number).collect())).collect();
        cx.emit(SearchPanelEvent::OpenInEditor { query, files });
    }

    fn status_line(&self) -> Option<String> {
        if let Some(message) = &self.error {
            return Some(message.clone());
        }
        if self.searching {
            return Some("Searching...".to_string());
        }
        let outcome = self.outcome.as_ref()?;
        let summary = if outcome.match_count == 0 {
            "No results".to_string()
        } else {
            let summary = format!("{} in {}", count_label(outcome.match_count, "result", "results"), count_label(outcome.files.len(), "file", "files"));
            if outcome.capped { format!("{summary}. Showing the first {RESULT_CAP}; narrow the search.") } else { summary }
        };
        Some(with_skipped_note(summary, outcome.skipped_files))
    }
}

fn with_skipped_note(summary: String, skipped_files: usize) -> String {
    if skipped_files == 0 {
        return summary;
    }
    format!("{summary}. {skipped_files} {} skipped (too large or binary)", if skipped_files == 1 { "file" } else { "files" })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn skipped_files_are_named_in_the_status() {
        assert_eq!(with_skipped_note("3 results in 1 file".to_string(), 0), "3 results in 1 file");
        assert_eq!(with_skipped_note("No results".to_string(), 4), "No results. 4 files skipped (too large or binary)");
        assert_eq!(with_skipped_note("No results".to_string(), 1), "No results. 1 file skipped (too large or binary)");
    }
}

impl SearchPanel {
    /// What stands in place of the result list: nothing typed yet, still searching, or no match.
    fn render_body_note(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if self.outcome.as_ref().is_some_and(|outcome| outcome.match_count > 0) {
            return None;
        }
        if self.searching {
            return Some(results_view::note_column().child(ui::spinner(theme::palette(cx).text_muted)).into_any_element());
        }
        if self.error.is_some() {
            return Some(results_view::state_note("warning", "Fix the search text or the file filters.", None, cx).into_any_element());
        }
        if self.outcome.is_none() {
            return Some(results_view::state_note("search", "Type to search this project.", None, cx).into_any_element());
        }
        let clear = Button::new("search-clear").outline().h(px(28.)).label("Clear search").on_click(cx.listener(|this, _, window, cx| {
            this.query.update(cx, |query, cx| query.set_value("", window, cx));
            this.search_now(cx);
        }));
        Some(results_view::state_note("search", "No results", Some(clear.into_any_element()), cx).into_any_element())
    }
}

impl Render for SearchPanel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = theme::palette(cx);
        let root = v_flex().size_full().bg(palette.panel);
        if self.root.is_none() {
            return root.child(results_view::state_note("folder", "Open a thread in a project folder to search it.", None, cx)).into_any_element();
        }
        let can_open = !self.searching && self.error.is_none() && self.outcome.as_ref().is_some_and(|outcome| outcome.match_count > 0);
        let status = self.status_line().map(|line| {
            let color = if self.error.is_some() { palette.red } else { palette.text_muted };
            h_flex()
                .flex_none()
                .px(px(14.))
                .py_1()
                .gap_2()
                .items_center()
                .child(div().flex_1().min_w_0().text_size(ui::kit::tokens::text_ui_sm(cx)).text_color(color).child(line))
                .children(can_open.then(|| {
                    Button::new("search-open-in-editor").xsmall().ghost().label("Open in editor").tooltip("Edit every result line in one tab, then save to write them back").on_click(cx.listener(|this, _, _, cx| this.open_in_editor(cx)))
                }))
        });
        let results = match self.render_body_note(cx) {
            Some(note) => note,
            None => self.render_results(cx).into_any_element(),
        };
        root.child(self.render_header(cx)).child(self.render_inputs(cx)).children(status).child(results).into_any_element()
    }
}
