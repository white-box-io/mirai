//! Search and replace across a project folder, with results grouped by file.

mod atomic_write;
mod folder_search;
pub use folder_search::set_settings_exclude;
mod results_view;
mod text_search;

use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::dialog::{DialogAction, DialogClose, DialogFooter};
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::{ActiveTheme as _, Disableable as _, Selectable as _, Sizable as _, WindowExt as _, h_flex, v_flex};
use gpui_kit::*;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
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
        window.open_dialog(cx, move |dialog, _, _| {
            let panel = panel.clone();
            dialog
                .title("Replace all")
                .child(v_flex().gap_2().child(div().text_sm().child(detail.clone())))
                .footer(
                    DialogFooter::new()
                        .child(DialogClose::new().child(Button::new("search-replace-cancel").label("Cancel").outline()))
                        .child(DialogAction::new().child(Button::new("search-replace-ok").label("Replace all").danger())),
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

const NARROW_BELOW: f32 = 340.;
static PANEL_WIDTH: AtomicU32 = AtomicU32::new(0);

fn is_narrow() -> bool {
    let width = PANEL_WIDTH.load(Ordering::Relaxed) as f32;
    width > 0. && width < NARROW_BELOW
}

/// An invisible element that records the panel width, so the option toggles can move into the filters row.
fn width_probe() -> impl IntoElement {
    canvas(
        |bounds, window, _| {
            let width = f32::from(bounds.size.width) as u32;
            let old = PANEL_WIDTH.swap(width, Ordering::Relaxed);
            if old == 0 || ((old as f32) < NARROW_BELOW) != ((width as f32) < NARROW_BELOW) {
                window.refresh();
            }
        },
        |_, _, _, _| {},
    )
    .absolute()
    .size_full()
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
    fn render_option_button(&self, id: &'static str, icon: IconName, tooltip: &'static str, on: bool, change: fn(&mut SearchOptions), cx: &mut Context<Self>) -> impl IntoElement + use<> {
        Button::new(id)
            .small()
            .ghost()
            .icon(icon)
            .tooltip(tooltip)
            .selected(on)
            .on_click(cx.listener(move |this, _, _, cx| this.toggle_option(change, cx)))
    }

    fn render_inputs(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme().clone();
        let options = self.options;
        let toggles = h_flex()
            .gap_0p5()
            .child(self.render_option_button("search-case", IconName::CaseSensitive, "Match case", options.case_sensitive, |options| options.case_sensitive = !options.case_sensitive, cx))
            .child(self.render_option_button("search-word", IconName::WholeWord, "Match whole word", options.whole_word, |options| options.whole_word = !options.whole_word, cx))
            .child(self.render_option_button("search-regex", IconName::Regex, "Use regular expression", options.regex, |options| options.regex = !options.regex, cx));
        let can_replace = !self.searching && self.outcome.as_ref().is_some_and(|outcome| outcome.match_count > 0);
        let replace_toggle = Button::new("search-replace-toggle")
            .ghost()
            .with_size(ui::ICON_BUTTON)
            .icon(if self.show_replace { IconName::ChevronDown } else { IconName::ChevronRight })
            .tooltip("Toggle replace")
            .on_click(cx.listener(|this, _, _, cx| {
                this.show_replace = !this.show_replace;
                cx.notify();
            }));
        let filters_toggle = Button::new("search-filters-toggle")
            .ghost()
            .with_size(ui::ICON_BUTTON)
            .icon(IconName::Ellipsis)
            .tooltip("Files to include and exclude")
            .selected(self.show_filters)
            .on_click(cx.listener(|this, _, _, cx| {
                this.show_filters = !this.show_filters;
                cx.notify();
            }));
        let replace_row = self.show_replace.then(|| {
            h_flex().gap_1().items_center().pl(ui::ICON_BUTTON + px(4.)).child(div().flex_1().min_w_0().child(Input::new(&self.replacement))).child(
                Button::new("search-replace-all")
                    .xsmall()
                    .outline()
                    .icon(IconName::ReplaceAll)
                    .tooltip("Replace all")
                    .disabled(!can_replace)
                    .on_click(cx.listener(|this, _, window, cx| this.ask_replace_all(window, cx))),
            )
        });
        let narrow = is_narrow();
        let (suffix_toggles, filter_toggles) = if narrow { (None, Some(toggles)) } else { (Some(toggles), None) };
        let filters = self.show_filters.then(|| {
            v_flex().gap_1().pl(ui::ICON_BUTTON + px(4.)).children(filter_toggles).child(Input::new(&self.include)).child(Input::new(&self.exclude))
        });
        let query_input = Input::new(&self.query);
        let query_input = match suffix_toggles {
            Some(toggles) => query_input.suffix(toggles),
            None => query_input,
        };
        v_flex()
            .relative()
            .flex_none()
            .gap_1()
            .p_2()
            .border_b_1()
            .border_color(theme.sidebar_border)
            .child(width_probe())
            .child(h_flex().gap_1().items_center().child(replace_toggle).child(div().flex_1().min_w_0().child(query_input)).child(filters_toggle))
            .children(replace_row)
            .children(filters)
    }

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

impl Render for SearchPanel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let root = v_flex().size_full().bg(theme.sidebar);
        if self.root.is_none() {
            return root.child(ui::muted_row("Open a thread in a project folder to search it.", cx)).into_any_element();
        }
        let can_open = !self.searching && self.error.is_none() && self.outcome.as_ref().is_some_and(|outcome| outcome.match_count > 0);
        let status = self.status_line().map(|line| {
            let color = if self.error.is_some() { theme.danger } else { theme.muted_foreground };
            h_flex()
                .flex_none()
                .px_2()
                .py_1()
                .gap_2()
                .items_center()
                .child(div().flex_1().min_w_0().text_xs().text_color(color).child(line))
                .children(can_open.then(|| {
                    Button::new("search-open-in-editor").xsmall().ghost().label("Open in editor").tooltip("Edit every result line in one tab, then save to write them back").on_click(cx.listener(|this, _, _, cx| this.open_in_editor(cx)))
                }))
        });
        root.child(self.render_inputs(cx)).children(status).child(self.render_results(cx)).into_any_element()
    }
}
