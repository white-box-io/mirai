//! Split view: a second editor to the right of or below the shown one, with a draggable divider.
//! It shows the same file as a tab; `split_sync` keeps its own editor state in step with the tab's.

use std::cell::Cell;
use std::path::Path;
use std::rc::Rc;
use std::sync::atomic::{AtomicU32, Ordering};

use gpui_component::input::Editor;
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::EditorPane;

/// Below this editor width the side preview stacks vertically instead of sitting side by side.
const STACK_BELOW: f32 = 700.;
static PANE_WIDTH: AtomicU32 = AtomicU32::new(0);
const MIN_PANE: f32 = 120.;
const DIVIDER_THICKNESS: f32 = 4.;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SplitDirection {
    Right,
    Down,
}

/// Direction, divider position and drag state of the open split.
pub(crate) struct SplitLayout {
    direction: SplitDirection,
    /// Share of the space the first pane takes, kept while the split stays open.
    ratio: f32,
    dragging: bool,
    bounds: Rc<Cell<Bounds<Pixels>>>,
}

impl Default for SplitLayout {
    fn default() -> Self {
        Self { direction: SplitDirection::Right, ratio: 0.5, dragging: false, bounds: Rc::default() }
    }
}

/// An invisible element that records the editor width, so the side preview can choose its direction.
pub(crate) fn width_probe() -> impl IntoElement {
    canvas(
        move |bounds, window, cx| {
            let width = f32::from(bounds.size.width) as u32;
            let old = PANE_WIDTH.swap(width, Ordering::Relaxed);
            if (old as f32 >= STACK_BELOW) != (width as f32 >= STACK_BELOW) {
                // A refresh asked for during paint is dropped; redraw this view right after the frame instead.
                let view = window.current_view();
                window.defer(cx, move |_, cx| cx.notify(view));
            }
        },
        |_, _, _, _| {},
    )
    .absolute()
    .size_full()
}

pub(crate) fn is_narrow() -> bool {
    (PANE_WIDTH.load(Ordering::Relaxed) as f32) < STACK_BELOW
}

/// The first pane's share for a pointer at `position` inside `bounds`, keeping both panes at least `MIN_PANE`.
fn ratio_at(position: Point<Pixels>, bounds: Bounds<Pixels>, direction: SplitDirection) -> Option<f32> {
    let (start, length, pointer) = match direction {
        SplitDirection::Right => (bounds.origin.x, bounds.size.width, position.x),
        SplitDirection::Down => (bounds.origin.y, bounds.size.height, position.y),
    };
    let length = f32::from(length);
    if length < MIN_PANE * 2. {
        return None;
    }
    let offset = f32::from(pointer - start).clamp(MIN_PANE, length - MIN_PANE - DIVIDER_THICKNESS);
    Some(offset / length)
}

/// Records the split container's bounds for the divider drag.
fn bounds_recorder(bounds: Rc<Cell<Bounds<Pixels>>>) -> impl IntoElement {
    canvas(move |area, _, _| bounds.set(area), |_, _, _, _| {}).absolute().size_full()
}

impl EditorPane {
    /// The file shown in the split, when there is one and it is still open.
    pub fn split_path(&self) -> Option<&Path> {
        let path = self.split.as_deref()?;
        self.files.iter().find(|file| file.path == path && !file.read_only).map(|file| file.path.as_path())
    }

    pub fn is_split(&self) -> bool {
        self.split_path().is_some()
    }

    /// Shows the active file in a second pane, to the right or below.
    pub fn split(&mut self, direction: SplitDirection, cx: &mut Context<Self>) {
        let Some(path) = self.files.get(self.active).filter(|file| Self::can_split(file)).map(|file| file.path.clone()) else { return };
        if self.split.is_none() {
            self.split_layout.ratio = 0.5;
        }
        self.split_layout.direction = direction;
        self.split = Some(path);
        self.report_host_editors(cx);
        cx.notify();
    }

    pub fn split_right(&mut self, cx: &mut Context<Self>) {
        self.split(SplitDirection::Right, cx);
    }

    pub fn close_split(&mut self, cx: &mut Context<Self>) {
        self.split = None;
        self.split_mirror = None;
        self.split_layout.dragging = false;
        self.report_host_editors(cx);
        cx.notify();
    }

    pub fn toggle_split(&mut self, cx: &mut Context<Self>) {
        if self.is_split() {
            self.close_split(cx);
        } else {
            self.split_right(cx);
        }
    }

    fn can_split(file: &crate::OpenFile) -> bool {
        !file.read_only && !file.markdown_view && !file.is_media()
    }

    fn drag_divider(&mut self, position: Point<Pixels>, cx: &mut Context<Self>) {
        let layout = &mut self.split_layout;
        if !layout.dragging {
            return;
        }
        if let Some(ratio) = ratio_at(position, layout.bounds.get(), layout.direction).filter(|ratio| *ratio != layout.ratio) {
            layout.ratio = ratio;
            cx.notify();
        }
    }

    fn render_divider(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let down = self.split_layout.direction == SplitDirection::Down;
        let line = div().flex_none().bg(::theme::palette(cx).line);
        div()
            .id("split-divider")
            .flex()
            .flex_none()
            .justify_center()
            .when(down, |divider| divider.flex_col().h(px(DIVIDER_THICKNESS)).w_full().cursor_row_resize())
            .when(!down, |divider| divider.w(px(DIVIDER_THICKNESS)).h_full().cursor_col_resize())
            .child(if down { line.h(px(1.)).w_full() } else { line.w(px(1.)).h_full() })
            .on_mouse_down(MouseButton::Left, cx.listener(|this, _, _, cx| {
                this.split_layout.dragging = true;
                cx.stop_propagation();
            }))
    }

    /// `body` beside the split pane; `body` alone when nothing is split.
    pub(crate) fn with_split(&self, body: AnyElement, cx: &mut Context<Self>) -> AnyElement {
        let split_file = self.split.as_deref().and_then(|path| self.files.iter().find(|file| file.path == path && Self::can_split(file)));
        let Some(split_file) = split_file else { return body };
        let Some(mirror) = self.split_mirror.as_ref().filter(|mirror| mirror.follows(split_file)) else { return body };
        let down = self.split_layout.direction == SplitDirection::Down;
        let ratio = self.split_layout.ratio;
        let second = Editor::new(&mirror.editor)
            .bordered(false)
            .p_0()
            .h(relative(1.))
            .font_family(theme::CODE_FONT)
            .text_size(px(theme::CODE_FONT_SIZE));
        let first_pane = div()
            .flex()
            .flex_none()
            .min_w_0()
            .min_h_0()
            .when(down, |pane| pane.w_full().h(relative(ratio)))
            .when(!down, |pane| pane.h_full().w(relative(ratio)))
            .child(body);
        let second_pane = div().flex().flex_1().min_w_0().min_h_0().pt(crate::pane_render::FIRST_LINE_GAP).bg(cx.theme().background).child(second);
        div()
            .id("editor-split")
            .relative()
            .flex()
            .flex_1()
            .min_h_0()
            .w_full()
            .min_w_0()
            .when(down, |container| container.flex_col())
            .child(bounds_recorder(self.split_layout.bounds.clone()))
            .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, _, cx| this.drag_divider(event.position, cx)))
            .on_mouse_up(MouseButton::Left, cx.listener(|this, _, _, _| this.split_layout.dragging = false))
            .on_mouse_up_out(MouseButton::Left, cx.listener(|this, _, _, _| this.split_layout.dragging = false))
            .child(first_pane)
            .child(self.render_divider(cx))
            .child(second_pane)
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn area() -> Bounds<Pixels> {
        Bounds { origin: point(px(100.), px(0.)), size: size(px(1000.), px(400.)) }
    }

    #[::core::prelude::v1::test]
    fn ratio_follows_pointer_and_keeps_minimum_panes() {
        assert_eq!(ratio_at(point(px(600.), px(0.)), area(), SplitDirection::Right), Some(0.5));
        assert_eq!(ratio_at(point(px(110.), px(0.)), area(), SplitDirection::Right), Some(0.12));
        assert_eq!(ratio_at(point(px(0.), px(400.)), area(), SplitDirection::Down), Some(276. / 400.));
    }

    #[::core::prelude::v1::test]
    fn tiny_area_keeps_ratio() {
        let tiny = Bounds { origin: point(px(0.), px(0.)), size: size(px(200.), px(200.)) };
        assert_eq!(ratio_at(point(px(50.), px(50.)), tiny, SplitDirection::Right), None);
    }
}
