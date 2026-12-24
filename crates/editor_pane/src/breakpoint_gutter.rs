//! Breakpoints in the editor gutter, and the paused line the debugger stops on.
//!
//! The pane never changes its own breakpoints: a click in the gutter or F9 asks the debugger with
//! [`EditorPaneEvent::ToggleBreakpoint`], and the debugger sends the new lines back with
//! [`EditorPane::set_breakpoint_lines`].
//!
//! Painting reads only the rows on screen: the breakpoint lines of a file are a sorted `Vec` looked
//! up by binary search, and the geometry comes from the rows the editor has already laid out.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use gpui_component::input::{EditorState, RopeExt as _};
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::*;

use crate::EditorPane;

/// Clicks this far right of the editor's left edge land on the git mark strip (see `quick_diff`).
const GIT_STRIP_WIDTH: f32 = 10.;
/// Width of the breakpoint column: right of the git strip, left of the line numbers.
const COLUMN_WIDTH: f32 = 14.;
const DOT_SIZE: f32 = 8.;
/// Opacity of the hover dot and of the paused line's highlight.
const HOVER_OPACITY: f32 = 0.35;
const PAUSED_OPACITY: f32 = 0.12;
/// Hidden lines to walk past (a fold) before giving up on the rows below.
const FOLD_SKIP: usize = 256;

/// What the pane asks the window to do: the debugger answers a breakpoint toggle with the new state, and the
/// Database page runs SQL sent from the editor.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EditorPaneEvent {
    ToggleBreakpoint { path: PathBuf, line: u32 },
    RunSql { sql: String },
    /// A test's run mark was clicked, or Run Test was picked from the right-click menu.
    RunTest { path: PathBuf, name: String },
    ShowTestOutput { path: PathBuf, name: String },
}

impl EventEmitter<EditorPaneEvent> for EditorPane {}

/// Breakpoint lines per file, the paused line, and the gutter row under the pointer.
#[derive(Default)]
pub struct BreakpointGutter {
    lines: HashMap<PathBuf, Vec<u32>>,
    paused: Option<(PathBuf, u32)>,
    hover: Option<u32>,
}

impl BreakpointGutter {
    /// Replaces a file's lines (sorted, no duplicates). True when the shown state changed.
    fn set_lines(&mut self, path: PathBuf, lines: Vec<u32>) -> bool {
        let changed = self.lines.get(&path) != Some(&lines);
        if changed {
            if lines.is_empty() {
                self.lines.remove(&path);
            } else {
                self.lines.insert(path, lines);
            }
        }
        changed
    }

    fn has(&self, path: &Path, line: u32) -> bool {
        self.lines.get(path).is_some_and(|lines| lines.binary_search(&line).is_ok())
    }

    fn set_paused(&mut self, at: Option<(PathBuf, u32)>) -> bool {
        if self.paused == at {
            return false;
        }
        self.paused = at;
        true
    }

    fn paused_line(&self, path: &Path) -> Option<u32> {
        self.paused.as_ref().filter(|(paused_path, _)| paused_path == path).map(|(_, line)| *line)
    }

    fn set_hover(&mut self, line: Option<u32>) -> bool {
        if self.hover == line {
            return false;
        }
        self.hover = line;
        true
    }
}

/// The rendered bounds of a buffer line, `None` while it is not laid out (folded, or off screen).
fn line_bounds(state: &EditorState, line: u32) -> Option<Bounds<Pixels>> {
    let start = state.text().line_start_offset(line as usize);
    state.range_to_bounds(&(start..start))
}

/// The buffer lines laid out inside the visible text area, with their bounds.
pub(crate) fn visible_rows(state: &EditorState, area: Bounds<Pixels>) -> Vec<(u32, Bounds<Pixels>)> {
    let Some(first) = state.first_visible_line() else {
        return Vec::new();
    };
    let row_count = state.visible_row_range().map_or(1, |rows| rows.len()).max(1);
    let mut rows = Vec::with_capacity(row_count);
    let mut misses = 0;
    for line in first..state.text().lines_len() {
        match line_bounds(state, line as u32) {
            Some(bounds) if bounds.top() <= area.bottom() => {
                rows.push((line as u32, bounds));
                misses = 0;
            }
            _ => {
                misses += 1;
                if misses > FOLD_SKIP {
                    break;
                }
            }
        }
        if rows.len() >= row_count {
            break;
        }
    }
    rows
}

/// The buffer line under a pointer at `y` in the text area.
fn line_at_y(state: &EditorState, area: Bounds<Pixels>, y: Pixels) -> Option<u32> {
    visible_rows(state, area).into_iter().find(|(_, bounds)| y >= bounds.top() && y < bounds.bottom()).map(|(line, _)| line)
}

impl EditorPane {
    /// The left edge of the breakpoint column, which the test marks share.
    pub(crate) fn breakpoint_column(&self, cx: &App) -> Option<f32> {
        let gutter = self.files.get(self.active)?.editor.read(cx).gutter_width()?;
        Some(GIT_STRIP_WIDTH.min(f32::from(gutter)))
    }

    /// The gutter row under the pointer, if any.
    pub(crate) fn breakpoint_hover(&self) -> Option<u32> {
        self.breakpoints.hover
    }

    pub(crate) fn has_breakpoint(&self, path: &Path, line: u32) -> bool {
        self.breakpoints.has(path, line)
    }

    /// The debugger's breakpoint lines for one file (0-based).
    pub fn set_breakpoint_lines(&mut self, path: PathBuf, mut lines: Vec<u32>, cx: &mut Context<Self>) {
        lines.sort_unstable();
        lines.dedup();
        if self.breakpoints.set_lines(path, lines) {
            cx.notify();
        }
    }

    /// The line the debugger is stopped on: a soft highlight across it and an arrow in the gutter.
    pub fn set_paused_line(&mut self, at: Option<(PathBuf, u32)>, cx: &mut Context<Self>) {
        if self.breakpoints.set_paused(at) {
            cx.notify();
        }
    }

    /// F9 on the cursor line: ask the debugger to toggle it.
    pub fn toggle_breakpoint_at_cursor(&mut self, cx: &mut Context<Self>) {
        let Some(file) = self.files.get(self.active) else { return };
        let path = file.path.clone();
        let line = file.editor.read(cx).cursor_position().line;
        cx.emit(EditorPaneEvent::ToggleBreakpoint { path, line });
    }

    /// The filled dots and the paused arrow, over the gutter of the visible rows only.
    pub(crate) fn render_breakpoint_dots(&self, cx: &App) -> Option<AnyElement> {
        let file = self.files.get(self.active)?;
        // Most frames have nothing to draw: skip the row walk unless this file has a dot to show.
        let paused = self.breakpoints.paused_line(&file.path);
        if self.breakpoints.hover.is_none() && paused.is_none() && !self.breakpoints.lines.contains_key(&file.path) {
            return None;
        }
        let area = self.text_area.get();
        let state = file.editor.read(cx);
        let gutter = state.gutter_width()?;
        let column = GIT_STRIP_WIDTH.min(f32::from(gutter));
        let paused = self.breakpoints.paused_line(&file.path);
        let hover = self.breakpoints.hover;
        let theme = cx.theme();
        let mut dots = Vec::new();
        for (line, bounds) in visible_rows(&state, area) {
            let top = f32::from(bounds.top() - area.origin.y) + (f32::from(bounds.size.height) - DOT_SIZE) / 2.;
            if self.breakpoints.has(&file.path, line) {
                dots.push(div().absolute().left(px(column)).top(px(top)).size(px(DOT_SIZE)).rounded_full().bg(theme.danger).into_any_element());
            } else if hover == Some(line) && self.tests.at(&file.path, line).is_none() {
                dots.push(div().absolute().left(px(column)).top(px(top)).size(px(DOT_SIZE)).rounded_full().bg(theme.danger.opacity(HOVER_OPACITY)).into_any_element());
            }
            if paused == Some(line) {
                dots.push(
                    div()
                        .absolute()
                        .left(px(column))
                        .top(px(top))
                        .w(px(DOT_SIZE))
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_size(px(DOT_SIZE))
                        .text_color(theme.danger)
                        .child("\u{25b6}")
                        .into_any_element(),
                );
            }
        }
        if dots.is_empty() {
            return None;
        }
        Some(div().absolute().top(px(0.)).left(px(0.)).size_full().children(dots).into_any_element())
    }

    /// The soft highlight across the paused line, drawn over the text so it reads like a tint.
    pub(crate) fn render_paused_line(&self, cx: &App) -> Option<AnyElement> {
        let file = self.files.get(self.active)?;
        let line = self.breakpoints.paused_line(&file.path)?;
        let area = self.text_area.get();
        let state = file.editor.read(cx);
        let bounds = line_bounds(&state, line)?;
        if bounds.bottom() < area.top() || bounds.top() > area.bottom() {
            return None;
        }
        let top = f32::from(bounds.top() - area.origin.y);
        let height = f32::from(bounds.size.height);
        let width = f32::from(area.size.width);
        let color = cx.theme().danger.opacity(PAUSED_OPACITY);
        Some(div().absolute().left(px(0.)).top(px(top)).w(px(width)).h(px(height)).bg(color).into_any_element())
    }

    /// The invisible strip in the gutter: hover shows a faint dot, a click asks for a toggle.
    pub(crate) fn render_breakpoint_gutter_input(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let file = self.files.get(self.active)?;
        let gutter = file.editor.read(cx).gutter_width()?;
        let column = GIT_STRIP_WIDTH.min(f32::from(gutter));
        Some(
            div()
                .id("breakpoint-gutter-input")
                .absolute()
                .left(px(column))
                .top(px(0.))
                .w(px(COLUMN_WIDTH))
                .h_full()
                .cursor_pointer()
                .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, _, cx| this.hover_breakpoint_row(event, cx)))
                .on_hover(cx.listener(|this, hovered: &bool, _, cx| {
                    if !hovered && this.breakpoints.set_hover(None) {
                        cx.notify();
                    }
                }))
                .on_mouse_down(MouseButton::Left, cx.listener(|this, event: &MouseDownEvent, _, cx| this.toggle_breakpoint_at(event, cx)))
                .into_any_element(),
        )
    }

    fn hover_breakpoint_row(&mut self, event: &MouseMoveEvent, cx: &mut Context<Self>) {
        let area = self.text_area.get();
        let line = self.files.get(self.active).and_then(|file| line_at_y(&file.editor.read(cx), area, event.position.y));
        if self.breakpoints.set_hover(line) {
            cx.notify();
        }
    }

    fn toggle_breakpoint_at(&mut self, event: &MouseDownEvent, cx: &mut Context<Self>) {
        let area = self.text_area.get();
        let clicked = self.files.get(self.active).and_then(|file| {
            let path = file.path.clone();
            line_at_y(&file.editor.read(cx), area, event.position.y).map(|line| (path, line))
        });
        let Some((path, line)) = clicked else { return };
        cx.stop_propagation();
        // A test's line runs the test; its breakpoint is set with F9 instead.
        if self.run_test_on_line(line, cx) {
            return;
        }
        cx.emit(EditorPaneEvent::ToggleBreakpoint { path, line });
    }
}
