//! What the shell integration marks let the terminal do: Ctrl+Up/Down jump between commands, and a click on
//! a command's pass/fail dot copies what that command printed.

use super::*;

impl TerminalView {
    /// Absolute line (scrollback above plus screen line) of the top screen row.
    fn screen_top_line(term: &Term<Listener>) -> usize {
        term.grid().history_size().saturating_sub(term.grid().display_offset())
    }

    pub(super) fn cursor_line(term: &Term<Listener>) -> usize {
        term.grid().history_size() + term.grid().cursor.point.line.0.max(0) as usize
    }

    /// Ctrl+Up / Ctrl+Down: scrolls the previous or next command's prompt to the top of the view.
    /// False when there are no commands to jump to (another shell, or a full-screen program), so the key
    /// goes to the program as usual.
    pub(super) fn jump_to_command(&mut self, up: bool, cx: &mut Context<Self>) -> bool {
        let mut term = self.term.lock();
        if self.shell.blocks.is_empty() || term.mode().contains(TermMode::ALT_SCREEN) {
            return false;
        }
        let from = self.jump_from.unwrap_or_else(|| if term.grid().display_offset() == 0 { Self::cursor_line(&term) } else { Self::screen_top_line(&term) });
        let target = self.shell.neighbour(from, up).map(|block| block.top);
        match target {
            Some(top) => {
                let history = term.grid().history_size();
                let wanted = history.saturating_sub(top) as i32;
                let current = term.grid().display_offset() as i32;
                term.scroll_display(Scroll::Delta(wanted - current));
                self.jump_from = Some(top);
            }
            None if !up => {
                term.scroll_display(Scroll::Bottom);
                self.jump_from = None;
            }
            None => {}
        }
        drop(term);
        cx.notify();
        true
    }

    /// The finished command whose dot is at this position (the dots sit in the left padding), if any.
    fn command_at_dot(&self, position: Point<Pixels>) -> Option<usize> {
        let layout = *self.layout.lock_safe();
        if position.x >= layout.origin.x || position.y < layout.origin.y {
            return None;
        }
        let row = (f32::from(position.y - layout.origin.y) / f32::from(layout.line_height).max(1.)) as usize;
        let line = Self::screen_top_line(&self.term.lock()) + row;
        self.shell.blocks.iter().position(|block| block.top == line && block.exit.is_some())
    }

    /// A click on a dot copies that command's output. True when the click was on a dot.
    pub(super) fn copy_output_at(&mut self, position: Point<Pixels>, cx: &mut Context<Self>) -> bool {
        let Some(index) = self.command_at_dot(position) else { return false };
        let text = {
            let term = self.term.lock();
            self.shell.output_lines(index, Self::cursor_line(&term)).map(|lines| output_text(&term, lines)).unwrap_or_default()
        };
        if text.is_empty() {
            self.show_notice("That command printed nothing", cx);
        } else {
            cx.write_to_clipboard(ClipboardItem::new_string(text));
            self.show_notice("Copied the command's output", cx);
        }
        true
    }

    /// Where to draw dots: each finished command's prompt line and whether it worked.
    pub(super) fn command_dots(&self) -> Vec<(usize, bool)> {
        self.shell.blocks.iter().filter_map(|block| block.exit.map(|code| (block.top, code == 0))).collect()
    }
}

/// The text on these absolute lines, with soft-wrapped lines joined and trailing blank lines dropped.
pub(super) fn output_text(term: &Term<Listener>, lines: std::ops::Range<usize>) -> String {
    let grid = term.grid();
    let history = grid.history_size() as i32;
    let last_screen_line = grid.screen_lines() as i32 - 1;
    let mut text = String::new();
    for absolute in lines {
        let line = absolute as i32 - history;
        if line < -history || line > last_screen_line {
            continue;
        }
        let row = &grid[Line(line)];
        let columns = grid.columns();
        let mut row_text: String = (0..columns).map(|column| row[Column(column)].c).filter(|character| *character != '\0').collect();
        let wraps = columns > 0 && row[Column(columns - 1)].flags.contains(Flags::WRAPLINE);
        if wraps {
            text.push_str(&row_text);
        } else {
            row_text.truncate(row_text.trim_end().len());
            text.push_str(&row_text);
            text.push('\n');
        }
    }
    text.truncate(text.trim_end().len());
    text
}
