use super::*;
use mouse_report::{BUTTON_LEFT, BUTTON_RIGHT, DRAG_FLAG, MOTION_NO_BUTTON};

impl TerminalView {
    /// Types text into the program, as a paste (bracketed when the program asked for it).
    pub fn paste(&mut self, text: &str) {
        let bracketed = self.term.lock().mode().contains(TermMode::BRACKETED_PASTE);
        self.input(paste_text::paste_payload(text, bracketed).into_bytes());
    }

    /// Types `text` as keys (VS Code's `terminal.sendText`): no paste brackets; Enter after it when `execute`.
    pub fn send_text(&mut self, text: &str, execute: bool) {
        let mut text = text.replace("\r\n", "\r").replace('\n', "\r");
        if execute && !text.ends_with('\r') {
            text.push('\r');
        }
        self.input(text.into_bytes());
    }

    pub(super) fn input(&mut self, bytes: impl Into<Cow<'static, [u8]>>) {
        {
            let mut term = self.term.lock();
            term.scroll_display(Scroll::Bottom);
            term.selection = None;
        }
        self.jump_from = None;
        write_bytes(&self.notifier, bytes);
    }

    pub(super) fn on_key_down(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let keystroke = &event.keystroke;
        if self.handle_find_key(keystroke, cx) {
            cx.stop_propagation();
            return;
        }
        let control_only = keystroke.modifiers.control && !keystroke.modifiers.alt;
        if control_only && keystroke.key == "f" && !keystroke.modifiers.shift {
            self.open_find(cx);
            cx.stop_propagation();
            return;
        }
        if control_only && keystroke.key == "c" && !keystroke.modifiers.shift {
            // Bound first: an `if let` keeps the lock guard alive through its block, and locking again there hangs.
            let selected = self.term.lock().selection_to_string().filter(|text| !text.is_empty());
            if let Some(selected) = selected {
                cx.write_to_clipboard(ClipboardItem::new_string(selected));
                self.term.lock().selection = None;
                cx.notify();
                cx.stop_propagation();
                return;
            }
        }
        if control_only && keystroke.modifiers.shift && keystroke.key == "c" {
            if let Some(selected) = self.term.lock().selection_to_string() {
                cx.write_to_clipboard(ClipboardItem::new_string(selected));
            }
            cx.stop_propagation();
            return;
        }
        if control_only && keystroke.modifiers.shift && keystroke.key == "f12" {
            self.write_debug_dump();
            cx.stop_propagation();
            return;
        }
        let plain_control = control_only && !keystroke.modifiers.shift && !keystroke.modifiers.platform;
        if plain_control && (keystroke.key == "up" || keystroke.key == "down") && self.jump_to_command(keystroke.key == "up", cx) {
            cx.stop_propagation();
            return;
        }
        if control_only && keystroke.key == "v" {
            if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
                self.paste(&text);
            }
            cx.stop_propagation();
            return;
        }
        let mode = *self.term.lock().mode();
        if let Some(bytes) = keys::to_esc_str(keystroke, mode) {
            self.input(bytes.into_owned().into_bytes());
            cx.stop_propagation();
            return;
        }
        if let Some(typed) = keystroke.key_char.clone().filter(|_| !keystroke.modifiers.control) {
            self.input(typed.into_bytes());
            cx.stop_propagation();
        }
    }

    /// Ctrl+Shift+F12: the grid as text, the cursor and the measured sizes, to `~/.mirai/terminal-debug.txt`.
    pub(super) fn write_debug_dump(&self) {
        let layout = *self.layout.lock_safe();
        let term = self.term.lock();
        let mut dump = format!(
            "grid {} columns x {} lines; term {} x {}; display_offset {}; mode {:?}\ncanvas {:?}\nvisible {:?}\ncell {:?} x {:?}\n",
            layout.columns,
            layout.lines,
            term.columns(),
            term.screen_lines(),
            term.grid().display_offset(),
            term.mode(),
            layout.canvas,
            layout.visible,
            layout.cell_width,
            layout.line_height,
        );
        let cursor = term.grid().cursor.point;
        dump.push_str(&format!("cursor line {} column {}\n", cursor.line.0, cursor.column.0));
        for line in 0..term.screen_lines() as i32 {
            let row: String = (0..term.columns()).map(|column| term.grid()[GridPoint::new(Line(line), Column(column))].c).collect();
            dump.push_str(&format!("{line:03}|{}\n", row.trim_end()));
        }
        let _ = std::fs::write(paths::mirai_dir().join("terminal-debug.txt"), dump);
    }

    /// The cell under the mouse on screen (not counting scrollback), zero-based.
    pub(super) fn screen_cell(&self, position: Point<Pixels>) -> (usize, usize) {
        let layout = *self.layout.lock_safe();
        let x = f32::from(position.x - layout.origin.x).max(0.);
        let y = f32::from(position.y - layout.origin.y).max(0.);
        let column = ((x / f32::from(layout.cell_width).max(1.)) as usize).min(layout.columns.saturating_sub(1));
        let line = ((y / f32::from(layout.line_height).max(1.)) as usize).min(layout.lines.saturating_sub(1));
        (column, line)
    }

    pub(super) fn grid_point(&self, position: Point<Pixels>) -> (GridPoint, Side) {
        let layout = *self.layout.lock_safe();
        let display_offset = self.term.lock().grid().display_offset() as i32;
        let x = f32::from(position.x - layout.origin.x).max(0.);
        let y = f32::from(position.y - layout.origin.y).max(0.);
        let cell_width = f32::from(layout.cell_width).max(1.);
        let column = ((x / cell_width) as usize).min(layout.columns.saturating_sub(1));
        let line = ((y / f32::from(layout.line_height).max(1.)) as i32).min(layout.lines as i32 - 1);
        let side = if x % cell_width > cell_width / 2. { Side::Right } else { Side::Left };
        (GridPoint::new(Line(line - display_offset), Column(column)), side)
    }

    pub(super) fn on_mouse_down(&mut self, event: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.focus_handle, cx);
        if event.modifiers.control && self.open_link_at(event.position, cx) {
            return;
        }
        if self.copy_output_at(event.position, cx) {
            return;
        }
        if self.mouse_reporting(event.modifiers.shift) {
            self.reporting_mouse = true;
            self.report_mouse(BUTTON_LEFT, event.position, &event.modifiers, true);
            return;
        }
        let (point, side) = self.grid_point(event.position);
        let kind = match event.click_count {
            2 => SelectionType::Semantic,
            3 => SelectionType::Lines,
            _ => SelectionType::Simple,
        };
        self.term.lock().selection = Some(Selection::new(kind, point, side));
        self.selecting = true;
        cx.notify();
    }

    pub(super) fn on_mouse_move(&mut self, event: &MouseMoveEvent, _: &mut Window, cx: &mut Context<Self>) {
        self.update_link_hover(event, cx);
        let mode = *self.term.lock().mode();
        if self.reporting_mouse {
            if event.pressed_button == Some(MouseButton::Left) && mode.intersects(TermMode::MOUSE_DRAG | TermMode::MOUSE_MOTION) {
                self.report_mouse(BUTTON_LEFT | DRAG_FLAG, event.position, &event.modifiers, true);
            }
            return;
        }
        if event.pressed_button.is_none() && mode.contains(TermMode::MOUSE_MOTION) && !event.modifiers.shift {
            self.report_mouse(MOTION_NO_BUTTON, event.position, &event.modifiers, true);
            return;
        }
        if !self.selecting || event.pressed_button != Some(MouseButton::Left) {
            return;
        }
        let (point, side) = self.grid_point(event.position);
        if let Some(selection) = self.term.lock().selection.as_mut() {
            selection.update(point, side);
        }
        cx.notify();
    }

    pub(super) fn on_mouse_up(&mut self, event: &MouseUpEvent, _: &mut Window, cx: &mut Context<Self>) {
        if self.reporting_mouse {
            self.reporting_mouse = false;
            self.report_mouse(BUTTON_LEFT, event.position, &event.modifiers, false);
            return;
        }
        self.selecting = false;
        let mut term = self.term.lock();
        if term.selection.as_ref().is_some_and(|selection| selection.is_empty()) {
            term.selection = None;
        }
        cx.notify();
    }

    pub(super) fn on_right_click(&mut self, event: &MouseDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        if self.mouse_reporting(event.modifiers.shift) {
            self.report_mouse(BUTTON_RIGHT, event.position, &event.modifiers, true);
            return;
        }
        if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
            self.paste(&text);
        }
    }

    pub(super) fn on_scroll(&mut self, event: &ScrollEvent, _: &mut Window, cx: &mut Context<Self>) {
        let line_height = self.layout.lock_safe().line_height.max(px(1.));
        self.scroll_remainder += f32::from(event.delta.pixel_delta(line_height).y) / f32::from(line_height);
        let lines = self.scroll_remainder.trunc() as i32;
        if lines == 0 {
            return;
        }
        self.scroll_remainder -= lines as f32;
        let mode = *self.term.lock().mode();
        if mode.contains(TermMode::MOUSE_MODE) {
            // The program asked for mouse events (Claude Code's full-screen view does): send the wheel as mouse reports.
            let button = if lines > 0 { WHEEL_UP } else { WHEEL_DOWN };
            let (column, line) = self.screen_cell(event.position);
            if let Some(report) = self.mouse_bytes(button, column, line, true) {
                write_bytes(&self.notifier, report.repeat(lines.unsigned_abs() as usize));
            }
        } else if mode.contains(TermMode::ALT_SCREEN) && mode.contains(TermMode::ALTERNATE_SCROLL) {
            // Arrow keys would walk a chat program's input history (Claude Code); page keys scroll its view.
            self.page_remainder += lines;
            let pages = self.page_remainder / LINES_PER_PAGE_KEY;
            if pages == 0 {
                return;
            }
            self.page_remainder -= pages * LINES_PER_PAGE_KEY;
            let key = if pages > 0 { "\x1b[5~" } else { "\x1b[6~" };
            write_bytes(&self.notifier, key.repeat(pages.unsigned_abs() as usize).into_bytes());
        } else {
            self.term.lock().scroll_display(Scroll::Delta(lines));
            cx.notify();
        }
    }
}
