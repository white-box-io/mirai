//! Ctrl+P quick open: "Go to file" over the project's files (gitignore respected), fuzzy matched.
//! A leading ">" switches the same box to commands (Ctrl+Shift+P), a leading ":" to go to line (Ctrl+G), and
//! "task " to the project's tasks.json tasks (Run task…).

use gpui_kit::component::command::{Command, CommandItem, CommandState};
use gpui_kit::component::kbd::Kbd;
use gpui_kit::component::{ActiveTheme as _, Sizable as _, WindowExt as _, h_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::{Arc, LazyLock, Mutex};

use editor_pane::symbols::{Symbol, SymbolJob};

use crate::command_palette::{self, parse_line_target};
use crate::fuzzy;
use crate::keymap::{self, GoToLine, GoToSymbol, GoToWorkspaceSymbol, OpenCommandPalette, OpenFileFinder, ShowShortcuts};
use crate::MiraiWindow;

const MAX_FILES: usize = 50_000;
const MAX_SHOWN: usize = 50;
const SKIPPED_FOLDERS: [&str; 2] = [".git", "node_modules"];

const MAX_CACHED_FILE_LISTS: usize = 3;
static FILE_LISTS: LazyLock<Mutex<FileLists>> = LazyLock::new(Default::default);

#[derive(Default)]
struct FileLists {
    entries: HashMap<PathBuf, Arc<Vec<String>>>,
    order: VecDeque<PathBuf>,
}

type OpenFile = Rc<dyn Fn(PathBuf, &mut Window, &mut App)>;
type OpenFileAt = Rc<dyn Fn(PathBuf, Option<u32>, &mut Window, &mut App)>;
type GoToLineAt = Rc<dyn Fn(u32, u32, &mut Window, &mut App)>;
type RunTaskNamed = Rc<dyn Fn(String, &mut Window, &mut App)>;

/// The text that switches the box to tasks, as in VS Code.
pub(crate) const TASK_PREFIX: &str = "task ";

#[derive(Clone)]
struct Callbacks {
    open_file: OpenFile,
    open_file_at: OpenFileAt,
    go_to_line: GoToLineAt,
    run_task: RunTaskNamed,
}

pub(crate) fn remember_recent(path: &Path) {
    crate::recent_files::remember(path);
}

fn recent_relative(root: &Path) -> Vec<String> {
    let recent = crate::recent_files::recent_under(root);
    recent.iter().filter_map(|path| path.strip_prefix(root).ok()).map(|relative| relative.to_string_lossy().replace('\\', "/")).collect()
}

fn cached_files(root: &Path) -> Option<Arc<Vec<String>>> {
    let mut lists = FILE_LISTS.lock().ok()?;
    let files = lists.entries.get(root).cloned()?;
    lists.touch(root);
    Some(files)
}

fn store_files(root: &Path, files: Arc<Vec<String>>) {
    if let Ok(mut lists) = FILE_LISTS.lock() {
        lists.entries.insert(root.to_path_buf(), files);
        lists.touch(root);
        while lists.entries.len() > MAX_CACHED_FILE_LISTS {
            let Some(oldest) = lists.order.pop_front() else { break };
            lists.entries.remove(&oldest);
        }
    }
}

impl FileLists {
    fn touch(&mut self, root: &Path) {
        self.order.retain(|known| known != root);
        self.order.push_back(root.to_path_buf());
    }
}

/// Forgets the cached file lists, so the next Ctrl+P reads the folders again (the exclude list changed).
pub(crate) fn forget_cached_file_lists() {
    if let Ok(mut lists) = FILE_LISTS.lock() {
        lists.entries.clear();
        lists.order.clear();
    }
}

fn walk_files(root: &Path) -> Vec<String> {
    let exclude = project_panel::ExcludeSnapshot::for_root(root);
    let walker = ignore::WalkBuilder::new(root)
        .hidden(false)
        .require_git(false)
        .filter_entry(move |entry| {
            let skipped = SKIPPED_FOLDERS.iter().any(|skipped| entry.file_name() == *skipped);
            !skipped && !exclude.is_excluded(entry.path(), entry.file_type().is_some_and(|kind| kind.is_dir()))
        })
        .build();
    let mut files: Vec<String> = walker
        .flatten()
        .filter(|entry| entry.file_type().is_some_and(|kind| kind.is_file()))
        .filter_map(|entry| entry.path().strip_prefix(root).ok().map(|relative| relative.to_string_lossy().replace('\\', "/")))
        .take(MAX_FILES)
        .collect();
    files.sort();
    files
}

/// A typed full path to a file on disk (like VS Code's Ctrl+P), with `/` separators.
fn existing_absolute_file(query: &str) -> Option<String> {
    let typed = query.trim().trim_matches('"');
    let path = Path::new(typed);
    (path.is_absolute() && path.is_file()).then(|| typed.replace('\\', "/"))
}

fn path_under(root: &Path, relative: &str) -> PathBuf {
    relative.split('/').fold(root.to_path_buf(), |path, part| path.join(part))
}

#[derive(Clone)]
struct Hit {
    relative: String,
    name: String,
    folder: String,
    name_positions: Vec<usize>,
}

fn make_hit(relative: &str, positions: &[usize]) -> Hit {
    let (folder, name) = relative.rsplit_once('/').unwrap_or(("", relative));
    let name_offset = if folder.is_empty() { 0 } else { folder.chars().count() + 1 };
    let name_positions = positions.iter().filter(|position| **position >= name_offset).map(|position| position - name_offset).collect();
    Hit { relative: relative.to_string(), name: name.to_string(), folder: folder.to_string(), name_positions }
}

/// The name cut into (text, matched) pieces so matched letters can be drawn bold.
fn highlight_runs(name: &str, positions: &[usize]) -> Vec<(String, bool)> {
    let mut runs: Vec<(String, bool)> = Vec::new();
    for (index, character) in name.chars().enumerate() {
        let matched = positions.contains(&index);
        match runs.last_mut() {
            Some((text, last_matched)) if *last_matched == matched => text.push(character),
            _ => runs.push((character.to_string(), matched)),
        }
    }
    runs
}

pub(crate) fn bold_matches(text: &str, positions: &[usize]) -> impl IntoElement + use<> {
    let runs = highlight_runs(text, positions);
    h_flex().flex_none().children(runs.into_iter().map(|(text, matched)| div().when(matched, |piece| piece.font_weight(FontWeight::BOLD)).child(text)))
}

fn file_row(hit: &Hit, cx: &App) -> impl IntoElement + use<> {
    let theme = cx.theme();
    h_flex()
        .flex_1()
        .min_w_0()
        .gap_2()
        .items_center()
        .child(ui::mirai_icon("file").small().text_color(theme.muted_foreground))
        .child(bold_matches(&hit.name, &hit.name_positions))
        .child(div().flex_1().min_w_0().truncate().text_xs().opacity(0.7).child(hit.folder.clone()))
}

fn command_row(label: &'static str, key: Option<SharedString>, positions: &[usize]) -> impl IntoElement + use<> {
    let keystrokes = key.map(|key| keymap::keystrokes_of(&key)).unwrap_or_default();
    h_flex()
        .flex_1()
        .min_w_0()
        .gap_2()
        .items_center()
        .child(div().flex_1().min_w_0().child(bold_matches(label, positions)))
        .when(!keystrokes.is_empty(), |row| row.child(h_flex().gap_1().children(keystrokes.into_iter().map(Kbd::new))))
}

fn symbol_row(symbol: &Symbol, positions: &[usize], cx: &App) -> impl IntoElement + use<> {
    let theme = cx.theme();
    h_flex()
        .flex_1()
        .min_w_0()
        .gap_2()
        .items_center()
        .pl(px(f32::from(symbol.depth) * 10.))
        .child(bold_matches(&symbol.name, positions))
        .child(div().flex_1().min_w_0().truncate().text_xs().text_color(theme.muted_foreground).child(symbol.kind))
        .child(div().flex_none().text_xs().text_color(theme.muted_foreground).child(format!("{}", symbol.line)))
}

fn task_row(task: &TaskRow, positions: &[usize], cx: &App) -> impl IntoElement + use<> {
    let theme = cx.theme();
    h_flex()
        .flex_1()
        .min_w_0()
        .gap_2()
        .items_center()
        .child(bold_matches(&task.label, positions))
        .child(div().flex_1().min_w_0().truncate().text_xs().text_color(theme.muted_foreground).child(task.detail.clone()))
        .when(task.default_build, |row| row.child(div().flex_none().text_xs().text_color(theme.muted_foreground).child("default build")))
}

fn text_row(text: String) -> impl IntoElement + use<> {
    div().flex_1().min_w_0().truncate().child(text)
}

/// What the typed text asks for: a file name, a command (after ">") or a line (after ":").
#[derive(Debug, PartialEq)]
enum Mode<'a> {
    Files(&'a str),
    Commands(&'a str),
    Line(&'a str),
    /// Only commands that have a key binding (after "?").
    Shortcuts(&'a str),
    /// Symbols of the shown file (after "@").
    Symbols(&'a str),
    /// The project's tasks (after "task ").
    Tasks(&'a str),
    /// Symbols across the project (after "#").
    WorkspaceSymbols(&'a str),
}

fn mode_of(query: &str) -> Mode<'_> {
    if let Some(rest) = query.strip_prefix(TASK_PREFIX) {
        return Mode::Tasks(rest);
    }
    if let Some(rest) = query.strip_prefix('#') {
        return Mode::WorkspaceSymbols(rest);
    }
    if let Some(rest) = query.strip_prefix('@') {
        return Mode::Symbols(rest);
    }
    if let Some(rest) = query.strip_prefix('>') {
        return Mode::Commands(rest);
    }
    if let Some(rest) = query.strip_prefix('?') {
        return Mode::Shortcuts(rest);
    }
    match query.strip_prefix(':') {
        Some(rest) => Mode::Line(rest),
        None => Mode::Files(query),
    }
}

enum Row {
    File(Hit),
    Command { index: usize, positions: Vec<usize> },
    Line { line: u32, column: u32 },
    Symbol { index: usize, positions: Vec<usize> },
    Task { index: usize, positions: Vec<usize> },
    WorkspaceSymbol { index: usize, positions: Vec<usize> },
    Message(String),
}

/// A tasks.json task as the picker lists it.
#[derive(Clone, Debug)]
struct TaskRow {
    label: String,
    detail: String,
    default_build: bool,
}

/// The tasks matching the query, best first; with no query the default build task leads, the rest in file order.
fn rank_tasks(tasks: &[TaskRow], query: &str) -> Vec<(usize, Vec<usize>)> {
    let query = query.trim();
    if query.is_empty() {
        let mut all: Vec<(usize, Vec<usize>)> = (0..tasks.len()).map(|index| (index, Vec::new())).collect();
        all.sort_by_key(|(index, _)| !tasks[*index].default_build);
        return all;
    }
    let lower = query.to_lowercase();
    let mut found: Vec<(i32, usize, Vec<usize>)> = tasks
        .iter()
        .enumerate()
        .filter_map(|(index, task)| {
            let (score, positions) = vscode_fuzzy::scorer::score_fuzzy(&task.label, query, &lower, true);
            (score > 0).then_some((score, index, positions))
        })
        .collect();
    found.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
    found.into_iter().map(|(_, index, positions)| (index, positions)).collect()
}

/// What Enter does on a row.
enum Target {
    File(PathBuf),
    FileAt { path: PathBuf, line: Option<u32> },
    Command { label: &'static str, action: fn() -> Box<dyn Action> },
    Line { line: u32, column: u32 },
    Task(String),
    Nothing,
}

pub struct FileFinder {
    state: Entity<CommandState>,
    root: Option<PathBuf>,
    files: Arc<Vec<String>>,
    loading: bool,
    query: String,
    commands: Vec<keymap::Command>,
    /// Name of the shown editor tab; None when no file is open (go to line has nothing to move).
    editor_name: Option<String>,
    rows: Vec<Row>,
    callbacks: Callbacks,
    symbols: Vec<Symbol>,
    /// The project's tasks, read when the box first shows tasks.
    tasks: Option<Vec<TaskRow>>,
    task_problem: Option<String>,
    symbols_loading: bool,
    symbol_job: Option<SymbolJob>,
    _symbol_task: Option<Task<()>>,
    /// The project's language servers, for "#" (symbols across the project).
    workspace_context: Option<Arc<editor_pane::workspace_symbols::WorkspaceSymbolContext>>,
    workspace_results: Vec<editor_pane::workspace_symbols::WorkspaceSymbolResult>,
    workspace_loading: bool,
    _workspace_task: Option<Task<()>>,
    /// Enter was pressed while the file list was still loading: open the top match when it arrives.
    enter_waiting: bool,
    _walk: Task<()>,
}

impl FileFinder {
    #[allow(clippy::too_many_arguments)]
    fn new(
        root: Option<PathBuf>,
        editor_name: Option<String>,
        symbol_job: Option<SymbolJob>,
        workspace_context: Option<Arc<editor_pane::workspace_symbols::WorkspaceSymbolContext>>,
        prefix: &str,
        callbacks: Callbacks,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let state = cx.new(|cx| CommandState::new(window, cx));
        if !prefix.is_empty() {
            state.update(cx, |state, cx| state.set_query(prefix.to_string(), window, cx));
        }
        let cached = root.as_deref().and_then(cached_files);
        let walk = match root.clone() {
            Some(walk_root) => cx.spawn_in(window, async move |this, cx| {
                let listing_root = walk_root.clone();
                let files = Arc::new(cx.background_executor().spawn(async move { walk_files(&listing_root) }).await);
                store_files(&walk_root, files.clone());
                let _ = this.update_in(cx, |finder, window, cx| {
                    finder.set_files(files, cx);
                    finder.open_first_if_enter_waited(window, cx);
                });
            }),
            None => Task::ready(()),
        };
        let mut finder = Self {
            state,
            loading: root.is_some() && cached.is_none(),
            root,
            files: cached.unwrap_or_default(),
            query: prefix.to_string(),
            commands: keymap::commands().into_iter().filter(|command| editor_name.is_some() || !command.editor_only).collect(),
            editor_name,
            rows: Vec::new(),
            callbacks,
            symbols: Vec::new(),
            tasks: None,
            task_problem: None,
            symbols_loading: false,
            symbol_job,
            _symbol_task: None,
            workspace_context,
            workspace_results: Vec::new(),
            workspace_loading: false,
            _workspace_task: None,
            enter_waiting: false,
            _walk: walk,
        };
        finder.start_symbols_if_wanted(cx);
        finder.search_workspace_if_wanted(cx);
        finder.load_tasks_if_wanted();
        finder.refresh_rows();
        finder
    }

    fn start_symbols_if_wanted(&mut self, cx: &mut Context<Self>) {
        if !matches!(mode_of(&self.query), Mode::Symbols(_)) {
            return;
        }
        let Some(job) = self.symbol_job.take() else { return };
        self.symbols_loading = true;
        self._symbol_task = Some(cx.spawn(async move |this, cx| {
            let symbols = cx.background_executor().spawn(async move { job.run() }).await;
            let _ = this.update(cx, |finder, cx| {
                finder.symbols = symbols;
                finder.symbols_loading = false;
                finder.refresh_rows();
                cx.notify();
            });
        }));
    }

    fn symbol_rows(&self, query: &str) -> Vec<Row> {
        if self.editor_name.is_none() {
            return vec![Row::Message("Open a file to list its symbols".to_string())];
        }
        if query.trim().is_empty() {
            return (0..self.symbols.len()).map(|index| Row::Symbol { index, positions: Vec::new() }).collect();
        }
        let mut found: Vec<(i32, usize, Vec<usize>)> =
            self.symbols.iter().enumerate().filter_map(|(index, symbol)| fuzzy::fuzzy_match(&symbol.name, query).map(|found| (found.score, index, found.positions))).collect();
        found.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
        found.into_iter().map(|(_, index, positions)| Row::Symbol { index, positions }).collect()
    }

    fn input_focus(&self, cx: &App) -> FocusHandle {
        self.state.read(cx).focus_handle(cx)
    }

    fn set_files(&mut self, files: Arc<Vec<String>>, cx: &mut Context<Self>) {
        self.files = files;
        self.loading = false;
        self.refresh_rows();
        cx.notify();
    }

    fn waits_for_files(&self) -> bool {
        self.loading && matches!(mode_of(&self.query), Mode::Files(_))
    }

    /// Enter pressed while the list has no selected row: the typed text is not applied yet, or the
    /// files are still loading. Returns the top row to open now, or Nothing and opens it once loaded.
    fn enter_before_rows_caught_up(&mut self, cx: &mut Context<Self>) -> Target {
        let typed = self.state.read(cx).query(cx).to_string();
        if typed != self.query {
            self.set_query(&typed, cx);
        }
        if self.waits_for_files() {
            self.enter_waiting = true;
            return Target::Nothing;
        }
        self.target_at(0)
    }

    fn open_first_if_enter_waited(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !std::mem::take(&mut self.enter_waiting) {
            return;
        }
        let target = self.target_at(0);
        run_target(target, &self.callbacks, window, cx);
    }

    fn set_query(&mut self, query: &str, cx: &mut Context<Self>) {
        self.query = query.to_string();
        self.start_symbols_if_wanted(cx);
        self.search_workspace_if_wanted(cx);
        self.load_tasks_if_wanted();
        self.refresh_rows();
        cx.notify();
    }

    fn refresh_rows(&mut self) {
        let query = self.query.clone();
        self.rows = match mode_of(&query) {
            Mode::Files(text) => self.file_rows(text),
            Mode::Commands(text) => self.command_rows(text, false),
            Mode::Shortcuts(text) => self.command_rows(text, true),
            Mode::Line(text) => self.line_rows(text),
            Mode::Symbols(text) => self.symbol_rows(text),
            Mode::Tasks(text) => self.task_rows(text),
            Mode::WorkspaceSymbols(text) => self.workspace_symbol_rows(text),
        };
    }

    fn file_rows(&self, query: &str) -> Vec<Row> {
        if let Some(absolute) = existing_absolute_file(query) {
            return vec![Row::File(make_hit(&absolute, &[]))];
        }
        let hits = if query.trim().is_empty() { self.recent_then_all() } else { self.best_matches(query) };
        hits.into_iter().map(Row::File).collect()
    }

    fn best_matches(&self, query: &str) -> Vec<Hit> {
        fuzzy::top_matches(&self.files, query, MAX_SHOWN).into_iter().map(|(index, found)| make_hit(&self.files[index], &found.positions)).collect()
    }

    fn recent_then_all(&self) -> Vec<Hit> {
        let mut shown = self.root.as_deref().map(recent_relative).unwrap_or_default();
        for relative in self.files.iter() {
            if shown.len() >= MAX_SHOWN {
                break;
            }
            if !shown.contains(relative) {
                shown.push(relative.clone());
            }
        }
        shown.truncate(MAX_SHOWN);
        shown.iter().map(|relative| make_hit(relative, &[])).collect()
    }

    fn command_rows(&self, query: &str, bound_only: bool) -> Vec<Row> {
        let recent = if bound_only { Vec::new() } else { command_palette::recent_commands() };
        command_palette::rank_commands(&self.commands, &recent, query)
            .into_iter()
            .filter(|ranked| !bound_only || self.commands[ranked.index].key.is_some())
            .map(|ranked| Row::Command { index: ranked.index, positions: ranked.positions })
            .collect()
    }

    fn load_tasks_if_wanted(&mut self) {
        if self.tasks.is_some() || !matches!(mode_of(&self.query), Mode::Tasks(_)) {
            return;
        }
        let Some(root) = &self.root else {
            self.tasks = Some(Vec::new());
            return;
        };
        let (tasks, problems) = vscode_tasks::run::load_tasks(root);
        self.task_problem = problems.into_iter().next();
        let rows = vscode_tasks::run::picker_rows(&tasks).into_iter().map(|(label, detail, default_build)| TaskRow { label, detail, default_build }).collect();
        self.tasks = Some(rows);
    }

    fn task_rows(&self, query: &str) -> Vec<Row> {
        let tasks = self.tasks.as_deref().unwrap_or_default();
        if tasks.is_empty() {
            let message = match (&self.root, &self.task_problem) {
                (None, _) => "Open a project folder first".to_string(),
                (_, Some(problem)) => problem.clone(),
                _ => "No tasks yet. Add them in .vscode/tasks.json, as in VS Code".to_string(),
            };
            return vec![Row::Message(message)];
        }
        rank_tasks(tasks, query).into_iter().map(|(index, positions)| Row::Task { index, positions }).collect()
    }

    fn line_rows(&self, query: &str) -> Vec<Row> {
        let Some(name) = &self.editor_name else { return vec![Row::Message("Open a file to go to a line".to_string())] };
        match parse_line_target(query) {
            Some((line, column)) => vec![Row::Line { line, column }],
            None => vec![Row::Message(format!("Type a line number in {name}, like 42 or 42:7"))],
        }
    }

    fn target_at(&self, row: usize) -> Target {
        match self.rows.get(row) {
            Some(Row::File(hit)) if Path::new(&hit.relative).is_absolute() => Target::File(PathBuf::from(&hit.relative)),
            Some(Row::File(hit)) => match &self.root {
                Some(root) => Target::File(path_under(root, &hit.relative)),
                None => Target::Nothing,
            },
            Some(Row::Command { index, .. }) => {
                let command = &self.commands[*index];
                Target::Command { label: command.label, action: command.action }
            }
            Some(Row::Line { line, column }) => Target::Line { line: *line, column: *column },
            Some(Row::Symbol { index, .. }) => Target::Line { line: self.symbols[*index].line, column: 1 },
            Some(Row::Task { index, .. }) => self.tasks.as_ref().and_then(|tasks| tasks.get(*index)).map_or(Target::Nothing, |task| Target::Task(task.label.clone())),
            Some(Row::WorkspaceSymbol { index, .. }) => self.workspace_symbol_target(*index),
            Some(Row::Message(_)) | None => Target::Nothing,
        }
    }

    fn placeholder(&self) -> &'static str {
        match mode_of(&self.query) {
            Mode::Files(_) => "Go to file… (type > for commands, : for a line, # for a symbol)",
            Mode::Commands(_) => "Type a command…",
            Mode::Shortcuts(_) => "Keyboard shortcuts…",
            Mode::Line(_) => "Type a line number…",
            Mode::Symbols(_) => "Go to symbol in file…",
            Mode::Tasks(_) => "Select the task to run…",
            Mode::WorkspaceSymbols(_) => "Go to symbol in project…",
        }
    }

    fn empty_message(&self) -> &'static str {
        match mode_of(&self.query) {
            Mode::Commands(_) | Mode::Shortcuts(_) => "No matching command",
            Mode::Symbols(_) if self.symbols_loading => "Reading symbols…",
            Mode::Symbols(_) => "No symbols found",
            Mode::Tasks(_) => "No matching task",
            Mode::WorkspaceSymbols(_) if self.workspace_loading => "Searching symbols…",
            Mode::WorkspaceSymbols(_) => "No matching symbols",
            Mode::Files(_) if self.root.is_none() => "Open a project folder first",
            Mode::Files(_) if self.loading => "Indexing files…",
            _ => "No matching files",
        }
    }

    fn items(&self) -> Vec<CommandItem> {
        self.rows
            .iter()
            .map(|row| match row {
                Row::File(hit) => {
                    let hit = hit.clone();
                    CommandItem::new().child(move |_, cx| file_row(&hit, cx))
                }
                Row::Command { index, positions } => {
                    let (label, key, positions) = (self.commands[*index].label, self.commands[*index].key.clone(), positions.clone());
                    CommandItem::new().child(move |_, _| command_row(label, key.clone(), &positions))
                }
                Row::Line { line, column } => {
                    let text = format!("Go to line {line}, column {column}");
                    CommandItem::new().child(move |_, _| text_row(text.clone()))
                }
                Row::Symbol { index, positions } => {
                    let (symbol, positions) = (self.symbols[*index].clone(), positions.clone());
                    CommandItem::new().child(move |_, cx| symbol_row(&symbol, &positions, cx))
                }
                Row::Task { index, positions } => {
                    let (task, positions) = (self.tasks.as_ref().map(|tasks| tasks[*index].clone()), positions.clone());
                    CommandItem::new().child(move |_, cx| match &task {
                        Some(task) => task_row(task, &positions, cx).into_any_element(),
                        None => div().into_any_element(),
                    })
                }
                Row::WorkspaceSymbol { index, positions } => self.workspace_symbol_item(*index, positions),
                Row::Message(message) => {
                    let message = message.clone();
                    CommandItem::new().child(move |_, _| text_row(message.clone()))
                }
            })
            .collect()
    }
}

impl Render for FileFinder {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let finder = cx.weak_entity();
        let confirm_finder = finder.clone();
        let callbacks = self.callbacks.clone();
        let message = self.empty_message();
        // Escape closes the box from any mode (the input alone would only clear the ">" and fall back to files).
        let key_finder = finder.clone();
        let close_on_escape = move |event: &KeyDownEvent, window: &mut Window, cx: &mut App| {
            if event.keystroke.key == "escape" {
                window.close_dialog(cx);
                cx.stop_propagation();
            }
        };
        // The list passes Enter up when no row is selected yet (typed text not applied, or files loading).
        let confirm_unselected = move |_: &gpui_kit::base::actions::Confirm, window: &mut Window, cx: &mut App| {
            let Ok(early) = key_finder.update(cx, |finder, cx| finder.enter_before_rows_caught_up(cx)) else { return };
            let Ok(callbacks) = key_finder.update(cx, |finder, _| finder.callbacks.clone()) else { return };
            run_target(early, &callbacks, window, cx);
        };
        let palette = Command::new(&self.state)
            .bordered(false)
            .rounded(cx.theme().radius_lg)
            .filterable(false)
            .placeholder(self.placeholder())
            .max_h(px(360.))
            .items(self.items())
            .empty(move |_, _, cx| ui::muted_row(message, cx))
            .on_query(move |query, _, cx| {
                let _ = finder.update(cx, |finder, cx| finder.set_query(query, cx));
            })
            .on_confirm(move |index, window, cx| {
                let Ok(target) = confirm_finder.update(cx, |finder, _| finder.target_at(index.row)) else { return };
                run_target(target, &callbacks, window, cx);
            });
        div().capture_key_down(close_on_escape).on_action(confirm_unselected).child(palette)
    }
}

fn run_target(target: Target, callbacks: &Callbacks, window: &mut Window, cx: &mut App) {
    if matches!(target, Target::Nothing) {
        return;
    }
    window.close_dialog(cx);
    match target {
        Target::File(path) => (callbacks.open_file)(path, window, cx),
        Target::FileAt { path, line } => (callbacks.open_file_at)(path, line, window, cx),
        Target::Line { line, column } => (callbacks.go_to_line)(line, column, window, cx),
        Target::Task(label) => (callbacks.run_task)(label, window, cx),
        Target::Command { label, action } => {
            command_palette::remember_command(label);
            window.dispatch_action(action(), cx);
        }
        Target::Nothing => {}
    }
}

mod window;
mod workspace_symbols;
#[cfg(test)]
mod tests;
