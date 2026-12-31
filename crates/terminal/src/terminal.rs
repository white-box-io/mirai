//! A real terminal inside Mirai, the way Zed does it: alacritty_terminal keeps the screen grid and talks to
//! the program through a ConPTY; this view draws the grid with GPUI, one shaped line per row in a fixed cell
//! width, and turns keys into the bytes a terminal sends (keys.rs, from Zed).
//! Copy: select with the mouse, Ctrl+C copies a selection (else it is the usual ^C). Paste: Ctrl+V or right click.

#[cfg(windows)]
mod bundled_conpty;
mod colors;
mod ext_env;
pub use ext_env::{EnvChange, EnvRule, set_extension_env};
mod find;
mod job;
mod keys;
mod links;
mod lock_ext;
mod mouse_report;
mod paste_text;
mod shell_marks;
pub mod shells;
#[cfg(all(test, windows))]
mod live_check;

#[cfg(windows)]
pub use bundled_conpty::use_bundled_conpty;

use std::borrow::Cow;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use alacritty_terminal::event::{Event as TermEvent, EventListener, Notify as _, OnResize as _, WindowSize};
use alacritty_terminal::event_loop::{EventLoop, Msg, Notifier};
use alacritty_terminal::grid::{Dimensions, Scroll};
use alacritty_terminal::index::{Column, Line, Point as GridPoint, Side};
use alacritty_terminal::selection::{Selection, SelectionType};
use alacritty_terminal::sync::FairMutex;
use alacritty_terminal::term::cell::Flags;
use alacritty_terminal::term::{Config, Term, TermMode};
use alacritty_terminal::tty;
use futures::StreamExt as _;
use futures::channel::mpsc::{UnboundedSender, unbounded};
use gpui_kit::component::scroll::{ScrollableElement as _, ScrollbarHandle};
use gpui_kit::*;

use colors::Palette;
use find::FindState;
use lock_ext::LockExt;
use shell_marks::{Mark, ShellState};

const DEFAULT_FONT_SIZE: f32 = 12.5;
/// 21 px lines at the default size.
const LINE_HEIGHT_RATIO: f32 = 1.68;
static FONT_SIZE_BITS: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(DEFAULT_FONT_SIZE.to_bits());
static FONT_FAMILY: std::sync::Mutex<String> = std::sync::Mutex::new(String::new());
static FONT_GENERATION: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// Settings → Terminal: size in px (0 = 12.5) and font family (empty = the built-in code font). Every terminal repaints with it.
pub fn set_font(size: f32, family: &str) {
    let size = if size > 0. { size.clamp(8., 40.) } else { DEFAULT_FONT_SIZE };
    FONT_SIZE_BITS.store(size.to_bits(), std::sync::atomic::Ordering::Relaxed);
    *FONT_FAMILY.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = family.trim().to_string();
    FONT_GENERATION.fetch_add(1, std::sync::atomic::Ordering::Release);
}

fn current_font() -> (u64, f32, SharedString) {
    let generation = FONT_GENERATION.load(std::sync::atomic::Ordering::Acquire);
    let size = f32::from_bits(FONT_SIZE_BITS.load(std::sync::atomic::Ordering::Relaxed));
    let family = FONT_FAMILY.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).clone();
    let family = if family.is_empty() { theme::CODE_FONT.into() } else { family.into() };
    (generation, size, family)
}
pub const DEFAULT_SCROLLBACK_LINES: usize = 10_000;
static SCROLLBACK_LINES: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(DEFAULT_SCROLLBACK_LINES);

/// Applies to terminals created after this call.
pub fn set_scrollback_lines(lines: usize) {
    SCROLLBACK_LINES.store(lines.clamp(100, 1_000_000), std::sync::atomic::Ordering::Relaxed);
}

pub fn scrollback_lines() -> usize {
    SCROLLBACK_LINES.load(std::sync::atomic::Ordering::Relaxed)
}
/// Mouse-report button codes for the wheel (xterm SGR mouse protocol).
const WHEEL_UP: u8 = 64;
const WHEEL_DOWN: u8 = 65;
const LINES_PER_PAGE_KEY: i32 = 3;

/// What to run in the terminal.
#[derive(Clone)]
pub struct TerminalCommand {
    pub program: String,
    pub args: Vec<String>,
    pub cwd: PathBuf,
    pub env: HashMap<String, String>,
}

/// What reaches the view from the terminal's IO thread, in the order it happened: alacritty's events, and
/// the shell integration marks found in the output just before alacritty parsed it.
enum ViewEvent {
    Term(TermEvent),
    Mark(Mark),
}

/// Forwards alacritty's events (new output, title, exit, replies to queries) to the view.
#[derive(Clone)]
struct Listener(UnboundedSender<ViewEvent>);

impl EventListener for Listener {
    fn send_event(&self, event: TermEvent) {
        let _ = self.0.unbounded_send(ViewEvent::Term(event));
    }
}

/// Screen size in cells, as alacritty wants it.
#[derive(Clone, Copy, PartialEq)]
struct GridSize {
    columns: usize,
    lines: usize,
}

impl Dimensions for GridSize {
    fn total_lines(&self) -> usize {
        self.lines
    }
    fn screen_lines(&self) -> usize {
        self.lines
    }
    fn columns(&self) -> usize {
        self.columns
    }
}

/// Cell metrics and where the grid sits, measured each frame; mouse handlers read it.
#[derive(Clone, Copy, Default)]
struct Layout {
    origin: Point<Pixels>,
    cell_width: Pixels,
    line_height: Pixels,
    columns: usize,
    lines: usize,
    /// The part of the window the grid can show (debug dump).
    visible: Bounds<Pixels>,
    canvas: Bounds<Pixels>,
}

/// Lets the scrollbar read and move the terminal's scrollback. Offset 0 is the top of the history.
#[derive(Clone)]
struct ScrollbackHandle {
    term: Arc<FairMutex<Term<Listener>>>,
    layout: Arc<Mutex<Layout>>,
}

impl ScrollbackHandle {
    fn line_height(&self) -> Pixels {
        self.layout.lock_safe().line_height.max(px(1.))
    }

    fn lines_above_screen(&self) -> usize {
        let term = self.term.lock();
        term.grid().history_size().saturating_sub(term.grid().display_offset())
    }
}

impl ScrollbarHandle for ScrollbackHandle {
    fn viewport_bounds(&self) -> Bounds<Pixels> {
        self.layout.lock_safe().canvas
    }

    fn offset(&self) -> Point<Pixels> {
        point(px(0.), -(self.line_height() * self.lines_above_screen() as f32))
    }

    fn set_offset(&self, offset: Point<Pixels>) {
        let mut term = self.term.lock();
        let history = term.grid().history_size();
        let lines_above = ((-f32::from(offset.y) / f32::from(self.line_height())).round().max(0.) as usize).min(history);
        let wanted_display_offset = (history - lines_above) as i32;
        let current_display_offset = term.grid().display_offset() as i32;
        term.scroll_display(Scroll::Delta(wanted_display_offset - current_display_offset));
    }

    fn content_size(&self) -> Size<Pixels> {
        let total_lines = {
            let term = self.term.lock();
            term.grid().history_size() + term.screen_lines()
        };
        size(self.viewport_bounds().size.width, self.line_height() * total_lines as f32)
    }
}

pub enum TerminalEvent {
    TitleChanged,
    Exited,
    /// Ask or Fix was pressed: the window puts this in the chat box; nothing is sent until the user sends it.
    AskAgent(AskAgent),
}

impl EventEmitter<TerminalEvent> for TerminalView {}

pub struct TerminalView {
    term: Arc<FairMutex<Term<Listener>>>,
    /// None until the program runs.
    notifier: Arc<Mutex<Option<Notifier>>>,
    layout: Arc<Mutex<Layout>>,
    /// The program waits here until the first frame measured the real size: a TUI like Claude Code draws
    /// its first screen at the size it starts with, and a later resize leaves that screen half redrawn.
    pending: Option<(TerminalCommand, Listener)>,
    error: Option<String>,
    focus_handle: FocusHandle,
    title: String,
    exited: bool,
    child_pid: Option<u32>,
    selecting: bool,
    /// A mouse press went to the program (mouse reporting), so the release must too.
    reporting_mouse: bool,
    find: Option<FindState>,
    hover_link: Option<find::FindMatch>,
    scroll_remainder: f32,
    page_remainder: i32,
    /// Commands, exit codes and the current folder, from the PowerShell and Git Bash prompt hook.
    shell: ShellState,
    /// The prompt line Ctrl+Up/Down last jumped to; typing clears it.
    jump_from: Option<usize>,
    /// A short note in the corner, like "Copied output".
    notice: Option<SharedString>,
    /// The failed command (by its prompt line) whose Fix strip the user closed.
    dismissed_failure: Option<usize>,
    /// The failed command's strip text (prompt line, command, where it failed), read once per failure.
    failure_label: Option<(usize, SharedString, SharedString)>,
    _notice_timer: Option<Task<()>>,
    _events: Task<()>,
    font_generation: u64,
    font_size: f32,
    font_family: SharedString,
}

impl TerminalView {
    pub fn new(command: TerminalCommand, cx: &mut Context<Self>) -> Self {
        let (events, mut event_stream) = unbounded();
        let listener = Listener(events);
        let config = Config { scrolling_history: scrollback_lines(), ..Config::default() };
        let term = Arc::new(FairMutex::new(Term::new(config, &GridSize { columns: 80, lines: 24 }, listener.clone())));
        let notifier: Arc<Mutex<Option<Notifier>>> = Arc::new(Mutex::new(None));
        let layout = Arc::new(Mutex::new(Layout::default()));

        let events_task = cx.spawn({
            let term = term.clone();
            let notifier = notifier.clone();
            let layout = layout.clone();
            async move |this, cx| {
                // Marks wait here until the Wakeup for the output they came with, so the cursor is past them.
                let mut marks: Vec<Mark> = Vec::new();
                while let Some(event) = event_stream.next().await {
                    let mut redraw = false;
                    // Drain whatever else is queued so a burst of output costs one redraw.
                    let mut batch = vec![event];
                    while let Ok(more) = event_stream.try_recv() {
                        batch.push(more);
                    }
                    for event in batch {
                        let event = match event {
                            ViewEvent::Mark(mark) => {
                                marks.push(mark);
                                continue;
                            }
                            ViewEvent::Term(event) => event,
                        };
                        match event {
                            TermEvent::Wakeup => {
                                redraw = true;
                                if !marks.is_empty() {
                                    let (cursor_line, cursor_column) = {
                                        let term = term.lock();
                                        let cursor = term.grid().cursor.point;
                                        (term.grid().history_size() + cursor.line.0.max(0) as usize, cursor.column.0)
                                    };
                                    let found = std::mem::take(&mut marks);
                                    let _ = this.update(cx, |this, _| this.shell.apply(found, cursor_line, cursor_column));
                                }
                            }
                            TermEvent::PtyWrite(text) => write_bytes(&notifier, text.into_bytes()),
                            TermEvent::TextAreaSizeRequest(format) => {
                                let layout = *layout.lock_safe();
                                write_bytes(&notifier, format(window_size_of(&layout)).into_bytes());
                            }
                            TermEvent::ColorRequest(index, format) => {
                                let palette = current_palette(cx);
                                let overridden = term.lock().colors()[index];
                                write_bytes(&notifier, format(overridden.unwrap_or_else(|| palette.rgb_of(index))).into_bytes());
                            }
                            TermEvent::Title(title) => {
                                let _ = this.update(cx, |this, cx| {
                                    this.title = title;
                                    cx.emit(TerminalEvent::TitleChanged);
                                });
                            }
                            TermEvent::ChildExit(_) | TermEvent::Exit => {
                                let _ = this.update(cx, |this, cx| {
                                    this.exited = true;
                                    cx.emit(TerminalEvent::Exited);
                                    cx.notify();
                                });
                            }
                            _ => {}
                        }
                    }
                    if redraw && this.update(cx, |_, cx| cx.notify()).is_err() {
                        break;
                    }
                }
            }
        });

        let (font_generation, font_size, font_family) = current_font();
        Self {
            term,
            notifier,
            layout,
            pending: Some((command, listener)),
            error: None,
            focus_handle: cx.focus_handle(),
            title: String::new(),
            exited: false,
            child_pid: None,
            selecting: false,
            reporting_mouse: false,
            find: None,
            hover_link: None,
            scroll_remainder: 0.,
            page_remainder: 0,
            shell: ShellState::default(),
            jump_from: None,
            notice: None,
            dismissed_failure: None,
            failure_label: None,
            _notice_timer: None,
            _events: events_task,
            font_generation,
            font_size,
            font_family,
        }
    }

    /// Starts the program at the measured size, once.
    fn start_when_measured(&mut self) {
        let layout = *self.layout.lock_safe();
        if layout.columns == 0 {
            return;
        }
        let Some((mut command, listener)) = self.pending.take() else { return };
        ext_env::apply(&mut command.env);
        // A `claude` typed here looks for an editor whose folders hold this folder; Mirai adds it (`paths::ide`).
        paths::ide::note_folder(&command.cwd);
        self.term.lock().resize(GridSize { columns: layout.columns, lines: layout.lines });
        let program_name = command.program.clone();
        let command = shell_marks::with_integration(command);
        let send_mark = shell_marks::mark_sender(listener.0.clone());
        let options = tty::Options {
            shell: Some(tty::Shell::new(command.program, command.args)),
            working_directory: Some(command.cwd),
            drain_on_exit: true,
            env: command.env,
            #[cfg(windows)]
            escape_args: true,
        };
        let started = tty::new(&options, window_size_of(&layout), 0).and_then(|pty| {
            let child_pid = child_pid_of(&pty);
            let pty = shell_marks::MarkedPty::new(pty, send_mark);
            EventLoop::new(self.term.clone(), listener, pty, true, false).map(|event_loop| (event_loop, child_pid))
        });
        match started {
            Ok((event_loop, child_pid)) => {
                if let Some(pid) = child_pid {
                    job::adopt(pid);
                }
                self.child_pid = child_pid;
                *self.notifier.lock_safe() =Some(Notifier(event_loop.channel()));
                let _io_thread = event_loop.spawn();
            }
            Err(error) => {
                self.error = Some(start_error_message(&program_name, &error.to_string()));
                self.exited = true;
            }
        }
    }

    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    pub fn title(&self) -> &str {
        &self.title
    }

    /// The screen and the last lines of scrollback as plain text, for spotting printed urls.
    pub fn recent_text(&self) -> String {
        const HISTORY_LINES: i32 = 150;
        let term = self.term.lock();
        let grid = term.grid();
        let first_line = -(grid.history_size() as i32).min(HISTORY_LINES);
        let mut text = String::new();
        for line in first_line..grid.screen_lines() as i32 {
            let row = &grid[Line(line)];
            for column in 0..grid.columns() {
                text.push(row[Column(column)].c);
            }
            text.push('\n');
        }
        text
    }

    pub fn has_exited(&self) -> bool {
        self.exited
    }

    /// The shell's current folder, when its prompt hook has said (PowerShell and Git Bash started by Mirai).
    pub fn cwd(&self) -> Option<&Path> {
        self.shell.cwd.as_deref()
    }

    fn show_notice(&mut self, text: impl Into<SharedString>, cx: &mut Context<Self>) {
        self.notice = Some(text.into());
        self._notice_timer = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(std::time::Duration::from_millis(1400)).await;
            let _ = this.update(cx, |this, cx| {
                this.notice = None;
                cx.notify();
            });
        }));
        cx.notify();
    }

    pub fn focus(&self, window: &mut Window, cx: &mut App) {
        window.focus(&self.focus_handle, cx);
    }

}

mod term_ask;
mod term_input;
mod term_paint;
mod term_shell;
pub use term_ask::AskAgent;
use term_paint::*;
