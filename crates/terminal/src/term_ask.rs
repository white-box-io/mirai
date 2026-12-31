//! Asking the agent from the terminal. A finished selection gets a small Ask | Copy bar under it, and a
//! command that failed gets a strip at the bottom with Fix. Both hand the text to the window as
//! `TerminalEvent::AskAgent`; the window puts it in the chat box, and nothing runs until the user sends it.

use gpui_kit::component::Icon;

use super::shell_marks::CommandBlock;
use super::term_shell::output_text;
use super::*;

const STRIP_HEIGHT: f32 = 36.;
const BAR_GAP: f32 = 4.;
/// What a Fix or an Ask carries at most: the end of the output, where the error usually is.
const MAX_LINES: usize = 80;
const MAX_CHARS: usize = 6000;
/// Ctrl+C in bash (128 + SIGINT) and on Windows (STATUS_CONTROL_C_EXIT): stopped on purpose, nothing to fix.
const INTERRUPT_CODES: [i32; 2] = [130, -1073741510];

/// What the user asked the agent about.
#[derive(Clone, Debug, PartialEq)]
pub enum AskAgent {
    /// Text selected in the terminal, with the shell's name.
    Selection { shell: String, text: String },
    /// The last command failed: what was typed, its exit code, the end of what it printed, and where it ran.
    FailedCommand { command: String, exit: i32, output: String, cwd: Option<PathBuf> },
}

fn icon(name: &'static str) -> Icon {
    Icon::empty().path(format!("mirai-icons/{name}.svg")).size(px(16.))
}

/// The last lines of `text`, and at most `MAX_CHARS` of them.
pub(super) fn tail(text: &str) -> String {
    let lines: Vec<&str> = text.lines().collect();
    let kept = lines[lines.len().saturating_sub(MAX_LINES)..].join("\n");
    if kept.len() <= MAX_CHARS {
        return kept;
    }
    let mut cut = kept.len() - MAX_CHARS;
    while !kept.is_char_boundary(cut) {
        cut += 1;
    }
    kept[cut..].to_string()
}

fn file_name(path: &str) -> &str {
    path.rsplit(['/', '\\']).next().unwrap_or(path)
}

/// `src/a.rs:12:5` or `C:\x\login.php:88` as `a.rs:12` / `login.php:88`; urls and plain words give None.
fn path_with_line(word: &str) -> Option<String> {
    let word = word.trim_end_matches([':', '.', ';']);
    if word.contains("//") {
        return None;
    }
    for (index, _) in word.match_indices(':') {
        let (path, rest) = (&word[..index], &word[index + 1..]);
        let number: String = rest.chars().take_while(|character| character.is_ascii_digit()).collect();
        let name = file_name(path);
        if !number.is_empty() && name.len() > 2 && name.contains('.') && !name.starts_with('.') && !name.ends_with('.') {
            return Some(format!("{name}:{number}"));
        }
    }
    None
}

/// The first file and line an error names: `path:line`, or PHP's "in path on line N".
pub(super) fn first_location(output: &str) -> Option<String> {
    for line in output.lines() {
        if let Some((before, after)) = line.rsplit_once(" on line ") {
            let number: String = after.chars().take_while(|character| character.is_ascii_digit()).collect();
            let path = before.rsplit(' ').next().unwrap_or_default();
            if !number.is_empty() && file_name(path).contains('.') {
                return Some(format!("{}:{number}", file_name(path)));
            }
        }
        let words = line.split(|character: char| character.is_whitespace() || matches!(character, '(' | ')' | '"' | '\'' | ',' | '[' | ']' | '<' | '>'));
        if let Some(found) = words.filter_map(path_with_line).next() {
            return Some(found);
        }
    }
    None
}

/// The command typed after the prompt, wrapped lines joined.
fn command_text(term: &Term<Listener>, block: &CommandBlock) -> String {
    let grid = term.grid();
    let history = grid.history_size() as i32;
    let last_screen_line = grid.screen_lines() as i32 - 1;
    let columns = grid.columns();
    let mut text = String::new();
    let mut line = block.input as i32 - history;
    let mut start = block.column.min(columns);
    while line >= -history && line <= last_screen_line {
        let row = &grid[Line(line)];
        text.extend((start..columns).map(|column| row[Column(column)].c).filter(|character| *character != '\0'));
        let wraps = columns > 0 && row[Column(columns - 1)].flags.contains(Flags::WRAPLINE);
        if !wraps {
            break;
        }
        line += 1;
        start = 0;
    }
    text.trim().to_string()
}

/// The first two words of a command, enough to name it on the strip ("php -l", "npm run").
fn short_command(command: &str) -> String {
    let short = command.split_whitespace().take(2).collect::<Vec<_>>().join(" ");
    if short.chars().count() > 40 { short.chars().take(39).chain(['…']).collect() } else { short }
}

impl TerminalView {
    /// The newest finished command, when it failed (not stopped with Ctrl+C) and its strip wasn't closed.
    fn failed_command(&self) -> Option<usize> {
        let index = self.shell.blocks.iter().rposition(|block| block.exit.is_some())?;
        let block = self.shell.blocks[index];
        let code = block.exit?;
        let newest = index + 2 >= self.shell.blocks.len();
        (newest && code != 0 && !INTERRUPT_CODES.contains(&code) && self.dismissed_failure != Some(block.top)).then_some(index)
    }

    /// The end of a finished command's output.
    fn command_output(&self, term: &Term<Listener>, index: usize) -> String {
        let Some(lines) = self.shell.output_lines(index, Self::cursor_line(term)) else { return String::new() };
        let start = lines.start.max(lines.end.saturating_sub(MAX_LINES));
        tail(&output_text(term, start..lines.end))
    }

    /// The strip's words for the failed command, read from the grid once per failure.
    fn failure_label(&mut self, index: usize) -> (SharedString, SharedString) {
        let block = self.shell.blocks[index];
        if let Some((top, command, rest)) = &self.failure_label {
            if *top == block.top {
                return (command.clone(), rest.clone());
            }
        }
        let (command, output) = {
            let term = self.term.lock();
            (command_text(&term, &block), self.command_output(&term, index))
        };
        let command: SharedString = if command.is_empty() { "The last command".into() } else { short_command(&command).into() };
        let rest: SharedString = match first_location(&output) {
            Some(location) => format!("failed · {location}").into(),
            None => "failed".into(),
        };
        self.failure_label = Some((block.top, command.clone(), rest.clone()));
        (command, rest)
    }

    /// Fix: the failed command, its exit code and the end of its output go to the chat box.
    fn fix_failed_command(&mut self, index: usize, cx: &mut Context<Self>) {
        let Some(block) = self.shell.blocks.get(index).copied() else { return };
        let Some(exit) = block.exit else { return };
        let (command, output) = {
            let term = self.term.lock();
            (command_text(&term, &block), self.command_output(&term, index))
        };
        self.dismissed_failure = Some(block.top);
        cx.emit(TerminalEvent::AskAgent(AskAgent::FailedCommand { command, exit, output, cwd: self.shell.cwd.clone() }));
        cx.notify();
    }

    fn dismiss_failure(&mut self, index: usize, cx: &mut Context<Self>) {
        if let Some(block) = self.shell.blocks.get(index) {
            self.dismissed_failure = Some(block.top);
        }
        cx.notify();
    }

    /// Ask: the selected text goes to the chat box, and the selection clears.
    fn ask_about_selection(&mut self, cx: &mut Context<Self>) {
        let text = self.term.lock().selection_to_string().filter(|text| !text.trim().is_empty());
        let Some(text) = text else { return };
        self.term.lock().selection = None;
        let shell = if self.title.trim().is_empty() { "terminal".to_string() } else { self.title.trim().to_string() };
        cx.emit(TerminalEvent::AskAgent(AskAgent::Selection { shell, text: tail(&text) }));
        cx.notify();
    }

    fn copy_selection(&mut self, cx: &mut Context<Self>) {
        let text = self.term.lock().selection_to_string().filter(|text| !text.is_empty());
        if let Some(text) = text {
            cx.write_to_clipboard(ClipboardItem::new_string(text));
            self.term.lock().selection = None;
            self.show_notice("Copied", cx);
        }
    }

    /// Extra space under the grid while the strip shows, so it never covers the prompt.
    pub(super) fn strip_space(&self) -> Pixels {
        if self.failed_command().is_some() && !self.term.lock().mode().contains(TermMode::ALT_SCREEN) { px(STRIP_HEIGHT) } else { px(0.) }
    }

    /// The red strip under a failed command: what failed, where, Fix and close.
    pub(super) fn render_failure_strip(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if self.term.lock().mode().contains(TermMode::ALT_SCREEN) {
            return None;
        }
        let index = self.failed_command()?;
        let (command, rest) = self.failure_label(index);
        let roles = theme::palette(cx);
        let (raised, hover, line_strong, text, muted) = (roles.raised, roles.hover, roles.line_strong, roles.text, roles.text_muted);
        let fix = div()
            .id("terminal-fix")
            .flex_none()
            .h(px(24.))
            .px(px(8.))
            .flex()
            .items_center()
            .rounded(px(6.))
            .bg(raised)
            .border_1()
            .border_color(line_strong)
            .text_size(px(12.))
            .font_weight(FontWeight::MEDIUM)
            .text_color(text)
            .cursor_pointer()
            .hover(move |style| style.bg(hover))
            .child("Fix")
            .on_click(cx.listener(move |this, _, _, cx| this.fix_failed_command(index, cx)));
        let close = div()
            .id("terminal-fix-close")
            .flex_none()
            .size(px(28.))
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(8.))
            .cursor_pointer()
            .hover(move |style| style.bg(hover))
            .child(icon("close").text_color(muted))
            .on_click(cx.listener(move |this, _, _, cx| this.dismiss_failure(index, cx)));
        Some(
            div()
                .id("terminal-failed-strip")
                .occlude()
                .absolute()
                .left_0()
                .right_0()
                .bottom_0()
                .h(px(STRIP_HEIGHT))
                .flex()
                .items_center()
                .gap(px(8.))
                .pl(px(14.))
                .pr(px(6.))
                .border_t_1()
                .border_color(roles.red.opacity(0.25))
                .bg(roles.red.opacity(0.07))
                .cursor(CursorStyle::Arrow)
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation())
                .child(icon("error").text_color(roles.red))
                .child(div().flex_none().max_w(px(220.)).truncate().text_size(px(12.)).font_weight(FontWeight::MEDIUM).text_color(text).child(command))
                .child(div().flex_1().min_w_0().truncate().text_size(px(12.)).text_color(roles.text_soft).child(rest))
                .child(fix)
                .child(close)
                .into_any_element(),
        )
    }

    /// The Ask | Copy bar under a finished selection, while the terminal has focus.
    pub(super) fn render_selection_bar(&self, focused: bool, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !focused || self.selecting || self.reporting_mouse {
            return None;
        }
        let layout = *self.layout.lock_safe();
        let position = {
            let term = self.term.lock();
            let selection = term.selection.as_ref().filter(|selection| !selection.is_empty())?;
            let range = selection.to_range(&*term)?;
            let display_offset = term.grid().display_offset() as i32;
            let row = range.end.line.0 + display_offset;
            if row < 0 || row as usize >= layout.lines {
                return None;
            }
            let start_row = range.start.line.0 + display_offset;
            let column = if start_row == row { range.start.column.0 } else { 0 };
            point(layout.origin.x + layout.cell_width * column as f32, layout.origin.y + layout.line_height * (row + 1) as f32 + px(BAR_GAP))
        };
        let roles = theme::palette(cx);
        let (hover, text, soft) = (roles.menu_hover, roles.text, roles.text_soft);
        let ask = div()
            .id("terminal-ask")
            .h(px(28.))
            .pl(px(8.))
            .pr(px(10.))
            .flex()
            .items_center()
            .gap(px(6.))
            .rounded(px(6.))
            .text_size(px(12.))
            .font_weight(FontWeight::MEDIUM)
            .text_color(text)
            .cursor_pointer()
            .hover(move |style| style.bg(hover))
            .child(icon("threads").text_color(soft))
            .child("Ask")
            .on_click(cx.listener(|this, _, _, cx| this.ask_about_selection(cx)));
        let copy = div()
            .id("terminal-copy-selection")
            .h(px(28.))
            .px(px(10.))
            .flex()
            .items_center()
            .rounded(px(6.))
            .text_size(px(12.))
            .text_color(soft)
            .cursor_pointer()
            .hover(move |style| style.bg(hover))
            .child("Copy")
            .on_click(cx.listener(|this, _, _, cx| this.copy_selection(cx)));
        let bar = div()
            .id("terminal-ask-bar")
            .occlude()
            .flex()
            .items_center()
            .gap(px(2.))
            .p(px(4.))
            .rounded(px(10.))
            .bg(roles.menu)
            .border_1()
            .border_color(roles.menu_line)
            .shadow_md()
            .cursor(CursorStyle::Arrow)
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(ask)
            .child(div().w(px(1.)).h(px(16.)).mx(px(2.)).bg(roles.menu_line))
            .child(copy);
        Some(deferred(anchored().anchor(Anchor::TopLeft).position(position).child(bar)).into_any_element())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn locations_come_from_paths_and_php_messages() {
        assert_eq!(first_location("PHP Parse error: unexpected token in api/login.php on line 88").as_deref(), Some("login.php:88"));
        assert_eq!(first_location("error[E0425]: cannot find value\n --> src/main.rs:12:5").as_deref(), Some("main.rs:12"));
        assert_eq!(first_location("at C:\\work\\app\\User.php:41").as_deref(), Some("User.php:41"));
        assert_eq!(first_location("see http://localhost:8080/x for more"), None);
        assert_eq!(first_location("Time: 12:30"), None);
    }

    #[::core::prelude::v1::test]
    fn long_output_keeps_its_end() {
        let text = (0..200).map(|line| line.to_string()).collect::<Vec<_>>().join("\n");
        let kept = tail(&text);
        assert!(kept.starts_with("120\n"));
        assert!(kept.ends_with("199"));
        assert_eq!(short_command("php -l api/login.php"), "php -l");
    }
}
