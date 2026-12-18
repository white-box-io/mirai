//! The code overview on the editor's right edge (like VS Code and Zed): one thin bar per line, the visible
//! part as a lighter box. Click or drag on it to scroll there.

use gpui_component::input::EditorState;
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::*;
use ropey::LineType;
use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

pub const MINIMAP_WIDTH: Pixels = px(90.);
/// Height of one line in the overview. Long files keep it and the strip scrolls with the editor (like VS Code).
const LINE_PITCH: f32 = 2.;
const CHAR_WIDTH: f32 = 0.9;
const TAB_COLUMNS: usize = 4;
/// While typing, the full line list is rebuilt at most this often.
const REBUILD_INTERVAL: Duration = Duration::from_millis(200);

/// True when the key changed and the last rebuild is at least `interval` old.
fn due_for_rebuild(last: Option<Instant>, now: Instant, interval: Duration) -> bool {
    match last {
        None => true,
        Some(last) => now.duration_since(last) >= interval,
    }
}

/// Indent and length (in columns) of each line; rebuilt only when the text changes, throttled while typing.
#[derive(Default)]
pub struct MinimapCache {
    key: (u64, u64, usize, usize),
    lines: Arc<Vec<(u16, u16)>>,
    built_at: Option<Instant>,
}

impl MinimapCache {
    /// `revision` is the file's edit counter: it changes on every edit, even one that keeps the length (`a` to `b`).
    pub fn lines_for(&mut self, editor_id: u64, revision: u64, editor: &EditorState) -> Arc<Vec<(u16, u16)>> {
        let rope = editor.text();
        let key = (editor_id, revision, rope.len(), rope.len_lines(LineType::LF));
        let now = Instant::now();
        if key != self.key && due_for_rebuild(self.built_at, now, REBUILD_INTERVAL) {
            self.key = key;
            self.built_at = Some(now);
            self.lines = Arc::new(rope.lines(LineType::LF).map(|line| line_shape(&line.to_string())).collect());
        }
        self.lines.clone()
    }
}

fn line_shape(line: &str) -> (u16, u16) {
    let mut indent = 0usize;
    for character in line.chars() {
        match character {
            ' ' => indent += 1,
            '\t' => indent += TAB_COLUMNS,
            _ => break,
        }
    }
    let length = line.trim_end().chars().count().saturating_sub(line.len() - line.trim_start().len()) ;
    (indent.min(u16::MAX as usize) as u16, length.min(u16::MAX as usize) as u16)
}

/// How far the strip itself is scrolled, in pixels: the file's scroll ratio applied to the part that does not fit.
fn strip_offset(line_count: usize, strip_height: f32, view: (f32, f32)) -> f32 {
    let overflow = (LINE_PITCH * line_count as f32 - strip_height).max(0.);
    let scroll_range = 1. - view.1;
    let ratio = if scroll_range <= 0. { 0. } else { (view.0 / scroll_range).clamp(0., 1.) };
    ratio * overflow
}

thread_local! {
    /// True from a press on the strip until the button goes up, so a drag keeps scrolling outside the strip.
    static DRAGGING: Cell<bool> = const { Cell::new(false) };
}

/// The scroll position (≤ 0) that centres `fraction` of the file in the view, clamped to the file.
fn scroll_y_for(fraction: f32, content_height: f32, viewport_height: f32) -> f32 {
    let max_scroll = (content_height - viewport_height).max(0.);
    -(fraction * content_height - viewport_height / 2.).clamp(0., max_scroll)
}

/// Where the view box sits on the strip, as fractions of the file: (top, height). Works with word wrap,
/// because it uses the editor's own scroll height instead of line numbers.
fn view_fraction(scroll_y: f32, content_height: f32, viewport_height: f32) -> (f32, f32) {
    if content_height <= 0. {
        return (0., 1.);
    }
    ((-scroll_y / content_height).clamp(0., 1.), (viewport_height / content_height).clamp(0., 1.))
}

pub fn minimap(editor: Entity<EditorState>, lines: Arc<Vec<(u16, u16)>>, cx: &App) -> impl IntoElement {
    let state = editor.read(cx);
    let (content_height, viewport_height) = state.scroll_heights();
    let (content_height, viewport_height) = (f32::from(content_height), f32::from(viewport_height));
    let view = view_fraction(f32::from(state.scroll_offset().y), content_height, viewport_height);
    let bar_color = cx.theme().muted_foreground.opacity(0.45);
    let view_color = cx.theme().foreground.opacity(0.10);
    let strip_bounds: Rc<Cell<Bounds<Pixels>>> = Rc::new(Cell::new(Bounds::default()));
    let line_count = lines.len();

    let scroll_to = {
        let strip_bounds = strip_bounds.clone();
        let editor = editor.clone();
        Rc::new(move |position: Point<Pixels>, cx: &mut App| {
            let bounds = strip_bounds.get();
            let used_height = LINE_PITCH * line_count as f32;
            if used_height <= 0. {
                return;
            }
            editor.update(cx, |state, cx| {
                let (content_height, viewport_height) = state.scroll_heights();
                let view = view_fraction(f32::from(state.scroll_offset().y), f32::from(content_height), f32::from(viewport_height));
                let offset = strip_offset(line_count, f32::from(bounds.size.height), view);
                let fraction = ((f32::from(position.y - bounds.origin.y) + offset) / used_height).clamp(0., 1.);
                let y = scroll_y_for(fraction, f32::from(content_height), f32::from(viewport_height));
                let x = state.scroll_offset().x;
                state.set_scroll_offset(point(x, px(y)), cx);
            });
        })
    };
    let press_scroll = scroll_to.clone();
    let paint_bounds = strip_bounds.clone();
    div()
        .id("editor-minimap")
        .flex_none()
        .w(MINIMAP_WIDTH)
        .h_full()
        .cursor_pointer()
        .on_mouse_down(MouseButton::Left, move |event, _, cx| {
            DRAGGING.set(true);
            press_scroll(event.position, cx);
        })
        .child(
            canvas(
                move |bounds, _, _| paint_bounds.set(bounds),
                move |bounds, _, window, _| {
                    paint_strip(bounds, &lines, view, bar_color, view_color, window);
                    let drag_scroll = scroll_to.clone();
                    window.on_mouse_event(move |event: &MouseMoveEvent, phase, _, cx| {
                        if phase == DispatchPhase::Bubble && DRAGGING.get() && event.pressed_button == Some(MouseButton::Left) {
                            drag_scroll(event.position, cx);
                        }
                    });
                    window.on_mouse_event(|_: &MouseUpEvent, _, _, _| DRAGGING.set(false));
                },
            )
            .size_full(),
        )
}

fn paint_strip(bounds: Bounds<Pixels>, lines: &[(u16, u16)], view: (f32, f32), bar_color: Hsla, view_color: Hsla, window: &mut Window) {
    let strip_height = f32::from(bounds.size.height);
    let offset = strip_offset(lines.len(), strip_height, view);
    let first_line = (offset / LINE_PITCH) as usize;
    let last_line = (((offset + strip_height) / LINE_PITCH).ceil() as usize).min(lines.len());
    let bar_height = (LINE_PITCH * 0.7).max(1.);
    let max_width = f32::from(bounds.size.width) - 4.;
    for index in first_line..last_line {
        let (indent, length) = lines[index];
        if length == 0 {
            continue;
        }
        let x = (indent as f32 * CHAR_WIDTH).min(max_width);
        let width = (length as f32 * CHAR_WIDTH).min(max_width - x).max(1.);
        let origin = point(bounds.origin.x + px(2. + x), bounds.origin.y + px(index as f32 * LINE_PITCH - offset));
        window.paint_quad(fill(Bounds::new(origin, size(px(width), px(bar_height))), bar_color));
    }
    let used_height = LINE_PITCH * lines.len() as f32;
    let view_top = view.0 * used_height - offset;
    let view_height = (view.1 * used_height).max(12.);
    window.paint_quad(fill(Bounds::new(point(bounds.origin.x, bounds.origin.y + px(view_top)), size(bounds.size.width, px(view_height))), view_color));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn line_shape_counts_indent_and_text() {
        assert_eq!(line_shape("    echo 1;"), (4, 7));
        assert_eq!(line_shape("\tx"), (4, 1));
        assert_eq!(line_shape(""), (0, 0));
    }

    #[::core::prelude::v1::test]
    fn strip_scrolls_only_when_the_file_is_taller() {
        assert_eq!(strip_offset(100, 1000., (0.5, 0.1)), 0.);
        assert_eq!(strip_offset(1000, 500., (0., 0.1)), 0.);
        assert_eq!(strip_offset(1000, 500., (0.9, 0.1)), 1500.);
    }

    #[::core::prelude::v1::test]
    fn click_centres_the_view_and_reaches_both_ends() {
        assert_eq!(scroll_y_for(0.5, 10000., 1000.), -4500.);
        assert_eq!(scroll_y_for(0.0, 10000., 1000.), 0.);
        assert_eq!(scroll_y_for(1.0, 10000., 1000.), -9000.);
    }

    #[::core::prelude::v1::test]
    fn rebuilds_are_throttled_to_one_per_interval() {
        let start = Instant::now();
        assert!(due_for_rebuild(None, start, REBUILD_INTERVAL));
        assert!(!due_for_rebuild(Some(start), start + Duration::from_millis(100), REBUILD_INTERVAL));
        assert!(!due_for_rebuild(Some(start), start + Duration::from_millis(199), REBUILD_INTERVAL));
        assert!(due_for_rebuild(Some(start), start + Duration::from_millis(200), REBUILD_INTERVAL));
    }

    #[::core::prelude::v1::test]
    fn view_box_follows_the_scroll() {
        assert_eq!(view_fraction(-9000., 10000., 1000.), (0.9, 0.1));
        assert_eq!(view_fraction(0., 0., 1000.), (0., 1.));
    }
}
