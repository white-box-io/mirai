use super::*;
use find::{FindMatch, GridOverlay};

pub(super) fn write_bytes(notifier: &Arc<Mutex<Option<Notifier>>>, bytes: impl Into<Cow<'static, [u8]>>) {
    if let Some(notifier) = notifier.lock_safe().as_ref() {
        notifier.notify(bytes);
    }
}

pub(super) fn window_size_of(layout: &Layout) -> WindowSize {
    WindowSize {
        num_lines: layout.lines.max(1) as u16,
        num_cols: layout.columns.max(1) as u16,
        cell_width: f32::from(layout.cell_width) as u16,
        cell_height: f32::from(layout.line_height) as u16,
    }
}

pub(super) fn current_palette(cx: &mut AsyncApp) -> Palette {
    cx.update(|cx| theme_palette(cx))
}

pub(super) fn theme_palette(cx: &App) -> Palette {
    let roles = theme::palette(cx);
    colors::palette_for_theme(theme::is_dark(cx), roles.panel, roles.text_soft, roles.text)
}

impl Focusable for TerminalView {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

/// One row of the screen, ready to shape: its text and a color run per cell group.
pub(super) struct RowPaint {
    text: String,
    shown_columns: usize,
    runs: Vec<TextRun>,
    backgrounds: Vec<(usize, usize, Hsla)>,
}

impl Render for TerminalView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.start_when_measured();
        let generation = FONT_GENERATION.load(std::sync::atomic::Ordering::Acquire);
        if self.font_generation != generation {
            let (generation, size, family) = current_font();
            self.font_generation = generation;
            self.font_size = size;
            self.font_family = family;
        }
        let font_size = self.font_size;
        let font_family = self.font_family.clone();
        let waiting_for_size = self.pending.is_some();
        let palette = theme_palette(cx);
        let focused = self.focus_handle.is_focused(window);
        let term = self.term.clone();
        let notifier = self.notifier.clone();
        let layout = self.layout.clone();
        let exited = self.exited;
        let scrollback = ScrollbackHandle { term: self.term.clone(), layout: self.layout.clone() };
        let overlay = self.grid_overlay(self.layout.lock_safe().lines);
        let dots = self.command_dots();
        let notice = self.notice.clone().map(|text| {
            div()
                .absolute()
                .bottom_2()
                .right_4()
                .px_2()
                .py_1()
                .rounded_md()
                .border_1()
                .border_color(palette.foreground().opacity(0.3))
                .bg(palette.background())
                .text_color(palette.foreground())
                .text_sm()
                .child(text)
        });
        let strip_space = self.strip_space();
        let failure_strip = self.render_failure_strip(cx);
        let selection_bar = self.render_selection_bar(focused, cx);
        let find_bar = self.find_bar_text().map(|text| {
            div()
                .absolute()
                .top_2()
                .right_4()
                .px_2()
                .py_1()
                .rounded_md()
                .border_1()
                .border_color(palette.foreground().opacity(0.3))
                .bg(palette.background())
                .text_color(palette.foreground())
                .text_sm()
                .child(text)
        });
        div()
            .id("terminal")
            .track_focus(&self.focus_handle)
            .key_context("Terminal")
            .relative()
            .size_full()
            .cursor(CursorStyle::IBeam)
            .bg(palette.background())
            .px(px(16.))
            .pt(px(6.))
            .pb(px(10.) + strip_space)
            .on_key_down(cx.listener(Self::on_key_down))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::on_mouse_down))
            .on_mouse_down(MouseButton::Right, cx.listener(Self::on_right_click))
            .on_mouse_move(cx.listener(Self::on_mouse_move))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::on_mouse_up))
            .on_mouse_up(MouseButton::Right, cx.listener(Self::on_right_click_up))
            .on_scroll(cx.listener(Self::on_scroll))
            .child(
                canvas(
                    move |bounds, window, _| {
                        let font = font(font_family.clone());
                        let font_size = px(font_size);
                        let font_id = window.text_system().resolve_font(&font);
                        let cell_width = window.text_system().advance(font_id, font_size, 'm').map(|size| size.width).unwrap_or(px(8.));
                        let line_height = (font_size * LINE_HEIGHT_RATIO).round();
                        let columns = ((f32::from(bounds.size.width) / f32::from(cell_width)).floor() as usize).max(2);
                        let lines = ((f32::from(bounds.size.height) / f32::from(line_height)).floor() as usize).max(1);
                        let new_layout = Layout { origin: bounds.origin, cell_width, line_height, columns, lines, visible: window.content_mask().bounds, canvas: bounds };
                        let has_area = bounds.size.width > px(0.) && bounds.size.height > px(0.);
                        let resized = has_area && {
                            let mut stored = layout.lock_safe();
                            let changed = stored.columns != columns || stored.lines != lines;
                            *stored = new_layout;
                            changed
                        };
                        if resized {
                            term.lock().resize(GridSize { columns, lines });
                            if let Some(notifier) = notifier.lock_safe().as_mut() {
                                notifier.on_resize(window_size_of(&new_layout));
                            }
                        }
                        (new_layout, font, font_size, term, has_area, overlay, dots)
                    },
                    move |_, (layout, font, font_size, term, has_area, overlay, dots), window, cx| {
                        if has_area {
                            paint_grid(&term, &layout, font, font_size, &palette, focused && !exited, &overlay, &dots, window, cx);
                        }
                        if waiting_for_size && has_area {
                            // The size is known now; draw again so render() can start the program.
                            window.refresh();
                        }
                    },
                )
                .size_full(),
            )
            .vertical_scrollbar(&scrollback)
            .children(find_bar)
            .children(notice)
            .children(failure_strip)
            .children(selection_bar)
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn paint_grid(term: &FairMutex<Term<Listener>>, layout: &Layout, font: Font, font_size: Pixels, palette: &Palette, show_cursor: bool, overlay: &GridOverlay, dots: &[(usize, bool)], window: &mut Window, cx: &mut App) {
    let term = term.lock();
    paint_command_dots(term.grid().history_size(), term.grid().display_offset(), layout, dots, window);
    let content = term.renderable_content();
    let display_offset = content.display_offset as i32;
    let selection = content.selection;
    let cursor_point = content.cursor.point;
    let overrides = content.colors;
    let default_background = palette.background();
    let mut rows: Vec<RowPaint> = (0..layout.lines).map(|_| RowPaint { text: String::new(), shown_columns: 0, runs: Vec::new(), backgrounds: Vec::new() }).collect();

    for indexed in content.display_iter {
        let row_index = (indexed.point.line.0 + display_offset) as usize;
        let Some(row) = rows.get_mut(row_index) else { continue };
        let cell = indexed.cell;
        if cell.flags.contains(Flags::WIDE_CHAR_SPACER) {
            continue;
        }
        let mut foreground = palette.resolve(cell.fg, overrides);
        let mut background = palette.resolve(cell.bg, overrides);
        if cell.flags.contains(Flags::INVERSE) {
            std::mem::swap(&mut foreground, &mut background);
        }
        if cell.flags.contains(Flags::DIM) {
            foreground = foreground.opacity(0.7);
        }
        let selected = selection.is_some_and(|range| range.contains(indexed.point));
        if selected {
            background = palette.foreground().opacity(0.25);
        }
        let column = indexed.point.column.0;
        if background != default_background {
            match row.backgrounds.last_mut() {
                Some((_, end, color)) if *end == column && *color == background => *end = column + 1,
                _ => row.backgrounds.push((column, column + 1, background)),
            }
        }
        // Keep columns aligned: pad any gap the iterator skipped.
        let gap = blanks_before(row.shown_columns, column);
        if gap > 0 {
            row.text.push_str(&" ".repeat(gap));
            row.shown_columns += gap;
            push_run(&mut row.runs, gap, &font, palette.foreground(), false, false, false);
        }
        let character = if cell.flags.contains(Flags::HIDDEN) || cell.c == '\0' { ' ' } else { cell.c };
        row.text.push(character);
        row.shown_columns += 1;
        push_run(
            &mut row.runs,
            character.len_utf8(),
            &font,
            foreground,
            cell.flags.contains(Flags::BOLD),
            cell.flags.contains(Flags::ITALIC),
            cell.flags.intersects(Flags::ALL_UNDERLINES),
        );
    }

    for (row_index, row) in rows.into_iter().enumerate() {
        let top = layout.origin.y + layout.line_height * row_index as f32;
        for (start, end, color) in &row.backgrounds {
            let left = layout.origin.x + layout.cell_width * *start as f32;
            window.paint_quad(fill(Bounds::new(point(left, top), size(layout.cell_width * (*end - *start) as f32, layout.line_height)), *color));
        }
        paint_overlay_row(overlay, row_index as i32 - display_offset, top, layout, palette, window);
        let trimmed_end = row.text.trim_end().len();
        if trimmed_end == 0 {
            continue;
        }
        let runs = trim_runs(&row.runs, trimmed_end);
        let text = row.text[..trimmed_end].to_string();
        let shaped = window.text_system().shape_line(text.into(), font_size, &runs, Some(layout.cell_width));
        let _ = shaped.paint(point(layout.origin.x, top), layout.line_height, TextAlign::Left, None, window, cx);
    }

    let cursor_row = cursor_point.line.0 + display_offset;
    if show_cursor && cursor_row >= 0 && (cursor_row as usize) < layout.lines && term.mode().contains(TermMode::SHOW_CURSOR) {
        let left = layout.origin.x + layout.cell_width * cursor_point.column.0 as f32;
        let top = layout.origin.y + layout.line_height * cursor_row as f32;
        // A block one cell wide (7 px at the default size), see-through so the character under it stays readable.
        window.paint_quad(fill(Bounds::new(point(left, top), size(layout.cell_width.floor(), layout.line_height)), palette.foreground().opacity(0.55)));
    }
}

/// A small green or red dot in the left padding beside each finished command's prompt. A click copies its output.
fn paint_command_dots(history: usize, display_offset: usize, layout: &Layout, dots: &[(usize, bool)], window: &mut Window) {
    const DOT: f32 = 6.;
    let screen_top = history.saturating_sub(display_offset);
    for &(line, worked) in dots {
        let Some(row) = line.checked_sub(screen_top).filter(|row| *row < layout.lines) else { continue };
        let color = if worked { hsla(0.38, 0.6, 0.42, 1.) } else { hsla(0.0, 0.7, 0.5, 1.) };
        let top = layout.origin.y + layout.line_height * row as f32 + (layout.line_height - px(DOT)) / 2.;
        let left = layout.origin.x - px(DOT + 1.);
        window.paint_quad(fill(Bounds::new(point(left, top), size(px(DOT), px(DOT))), color).corner_radii(px(DOT / 2.)));
    }
}

/// Find highlights and the hovered-link underline for one grid line.
fn paint_overlay_row(overlay: &GridOverlay, line: i32, top: Pixels, layout: &Layout, palette: &Palette, window: &mut Window) {
    let cells_bounds = |span: &FindMatch, y: Pixels, height: Pixels| {
        let left = layout.origin.x + layout.cell_width * span.start as f32;
        Bounds::new(point(left, y), size(layout.cell_width * (span.end - span.start) as f32, height))
    };
    for span in overlay.matches.iter().filter(|span| span.line == line) {
        let is_current = overlay.current == Some(*span);
        let color = if is_current { hsla(0.08, 0.95, 0.55, 0.6) } else { hsla(0.14, 0.9, 0.5, 0.3) };
        window.paint_quad(fill(cells_bounds(span, top, layout.line_height), color));
    }
    if let Some(link) = overlay.link.filter(|link| link.line == line) {
        let underline_top = top + layout.line_height - px(2.);
        window.paint_quad(fill(cells_bounds(&link, underline_top, px(1.)), palette.foreground()));
    }
}

pub(super) fn push_run(runs: &mut Vec<TextRun>, len: usize, font: &Font, color: Hsla, bold: bool, italic: bool, underline: bool) {
    let mut run_font = font.clone();
    if bold {
        run_font.weight = FontWeight::BOLD;
    }
    if italic {
        run_font.style = FontStyle::Italic;
    }
    let underline = underline.then(|| UnderlineStyle { thickness: px(1.), color: Some(color), wavy: false });
    if let Some(last) = runs.last_mut() {
        if last.color == color && last.font == run_font && last.underline == underline {
            last.len += len;
            return;
        }
    }
    runs.push(TextRun { len, font: run_font, color, background_color: None, underline, strikethrough: None });
}

/// Runs cut to the first `byte_len` bytes (the row without its trailing blanks).
pub(super) fn trim_runs(runs: &[TextRun], byte_len: usize) -> Vec<TextRun> {
    let mut left = byte_len;
    let mut trimmed = Vec::new();
    for run in runs {
        if left == 0 {
            break;
        }
        let mut run = run.clone();
        run.len = run.len.min(left);
        left -= run.len;
        trimmed.push(run);
    }
    trimmed
}

#[cfg(windows)]
pub(super) fn child_pid_of(pty: &tty::Pty) -> Option<u32> {
    pty.child_watcher().pid().map(|pid| pid.get())
}

#[cfg(not(windows))]
pub(super) fn child_pid_of(_pty: &tty::Pty) -> Option<u32> {
    None
}

pub(super) fn start_error_message(program: &str, error: &str) -> String {
    format!("could not start {program}: {error}")
}

/// Pads a row with blanks up to `column`; returns how many blanks are missing.
pub(super) fn blanks_before(shown_columns: usize, column: usize) -> usize {
    column.saturating_sub(shown_columns)
}

/// Stops the program and everything it started when the view goes away.
impl Drop for TerminalView {
    fn drop(&mut self) {
        if let Some(notifier) = self.notifier.lock().ok().and_then(|notifier| notifier.as_ref().map(|notifier| notifier.0.clone())) {
            let _ = notifier.send(Msg::Shutdown);
        }
        if let Some(pid) = self.child_pid {
            job::kill_tree(pid);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn the_start_error_names_the_program() {
        assert_eq!(start_error_message("pwsh.exe", "not found"), "could not start pwsh.exe: not found");
    }

    #[::core::prelude::v1::test]
    fn blanks_fill_only_the_missing_columns() {
        assert_eq!(blanks_before(3, 5), 2);
        assert_eq!(blanks_before(5, 5), 0);
        assert_eq!(blanks_before(6, 5), 0);
    }
}
