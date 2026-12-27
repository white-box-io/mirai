//! Thin strip beside the list: a mark per run of changed rows, a box for what the list shows now.

use gpui_kit::*;
use office::side_by_side::RowKind;

use super::{DiffView, STRIP_WIDTH};
use crate::change_map;

const MIN_MARK_HEIGHT: Pixels = px(2.);

impl DiffView {
    pub(super) fn render_change_map(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let palette = ::theme::palette(cx);
        let track = palette.recess;
        let viewport_color = palette.text.opacity(0.2);
        let (added, modified, removed) = (palette.green, palette.amber, palette.red);
        let marks = self.marks.clone();
        let content_height = self.content_height();
        let scroll = self.list_scroll.clone();
        let view = cx.entity();
        let strip = canvas(
            |_, _, _| {},
            move |bounds, _, window, cx| {
                view.update(cx, |this, _| this.strip_bounds = bounds);
                window.paint_quad(fill(bounds, track));
                let strip_height = bounds.size.height;
                for mark in &marks {
                    let color = match mark.kind {
                        RowKind::Added => added,
                        RowKind::Removed => removed,
                        _ => modified,
                    };
                    let mark_size = size(bounds.size.width, (strip_height * mark.height).max(MIN_MARK_HEIGHT));
                    window.paint_quad(fill(Bounds::new(point(bounds.left(), bounds.top() + strip_height * mark.top), mark_size), color));
                }
                let base_handle = scroll.0.borrow().base_handle.clone();
                let (box_top, box_height) = change_map::viewport_box(-f32::from(base_handle.offset().y), f32::from(base_handle.bounds().size.height), content_height);
                let box_size = size(bounds.size.width, strip_height * box_height);
                window.paint_quad(fill(Bounds::new(point(bounds.left(), bounds.top() + strip_height * box_top), box_size), viewport_color));
                listen_for_strip_drag(view, window);
            },
        )
        .absolute()
        .size_full();
        div()
            .relative()
            .w(STRIP_WIDTH)
            .h_full()
            .flex_none()
            .cursor_pointer()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, event: &MouseDownEvent, _, cx| {
                    this.dragging_strip = true;
                    this.scroll_to_strip_y(event.position.y, cx);
                }),
            )
            .child(strip)
    }
}

fn listen_for_strip_drag(view: Entity<DiffView>, window: &mut Window) {
    window.on_mouse_event({
        let view = view.clone();
        move |event: &MouseMoveEvent, phase, _, cx| {
            if phase.bubble() && event.dragging() {
                view.update(cx, |this, cx| {
                    if this.dragging_strip {
                        this.scroll_to_strip_y(event.position.y, cx);
                    }
                });
            }
        }
    });
    window.on_mouse_event(move |_: &MouseUpEvent, _, _, cx| {
        view.update(cx, |this, _| this.dragging_strip = false);
    });
}
