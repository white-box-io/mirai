//! Re-wraps big texts once the editor width stops changing, not on every frame of a resize.

use std::time::{Duration, Instant};

use gpui::{px, Context, Pixels, Point};

use super::display_map::{BufferPoint, DisplayPoint};
use super::kind::InputModeKind;
use super::state::InputBaseState;

const WRAP_SETTLE_DELAY: Duration = Duration::from_millis(150);
const MIN_LINES_TO_DEFER_WRAP: usize = 2_000;

struct ScrollAnchor {
    buffer_point: BufferPoint,
    offset_in_row: Pixels,
}

impl<M: InputModeKind> InputBaseState<M> {
    /// The wrap width to lay out this frame with: the target, or the current one while a resize settles.
    pub(super) fn wrap_width_for_frame(
        &mut self,
        target_wrap_width: Option<Pixels>,
        cx: &mut Context<Self>,
    ) -> Option<Pixels> {
        let current_wrap_width = self.display_map.wrap_width();
        if current_wrap_width == target_wrap_width && self.last_layout.is_some() {
            self.pending_wrap_width = None;
            return target_wrap_width;
        }
        if !self.display_map.wrap_width_needs_rewrap(target_wrap_width) {
            self.pending_wrap_width = None;
            self.display_map.on_layout_changed(target_wrap_width, cx);
            return target_wrap_width;
        }
        if !self.should_defer_rewrap(current_wrap_width, target_wrap_width) {
            self.apply_wrap_width(target_wrap_width, cx);
            return target_wrap_width;
        }
        self.schedule_wrap_width(target_wrap_width, cx);
        current_wrap_width
    }

    fn should_defer_rewrap(&self, current: Option<Pixels>, target: Option<Pixels>) -> bool {
        self.last_layout.is_some()
            && current.is_some()
            && target.is_some()
            && self.display_map.buffer_line_count() >= MIN_LINES_TO_DEFER_WRAP
    }

    fn schedule_wrap_width(&mut self, target_wrap_width: Option<Pixels>, cx: &mut Context<Self>) {
        if self.pending_wrap_width == Some(target_wrap_width) {
            return;
        }
        self.pending_wrap_width = Some(target_wrap_width);
        self.wrap_settle_task = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(WRAP_SETTLE_DELAY).await;
            let _ = this.update(cx, |state, cx| {
                if state.pending_wrap_width == Some(target_wrap_width) {
                    state.apply_wrap_width(target_wrap_width, cx);
                    cx.notify();
                }
            });
        }));
    }

    fn apply_wrap_width(&mut self, wrap_width: Option<Pixels>, cx: &mut Context<Self>) {
        self.pending_wrap_width = None;
        let anchor = self.scroll_anchor();
        let started = Instant::now();
        self.display_map.on_layout_changed(wrap_width, cx);
        log_wrap_width_change(self.display_map.buffer_line_count(), started.elapsed());
        if let Some(anchor) = anchor {
            self.restore_scroll_anchor(anchor);
        }
        if self.is_multi_line() {
            self.mode.update_auto_grow(&self.display_map);
        }
    }

    fn scroll_anchor(&self) -> Option<ScrollAnchor> {
        if self.deferred_scroll_offset.is_some() {
            return None;
        }
        let line_height = self.last_layout.as_ref()?.line_height;
        let scroll_top = (-self.scroll_handle.offset().y).max(px(0.));
        let top_row = (scroll_top / line_height).floor() as usize;
        let offset_in_row = scroll_top - line_height * top_row as f32;
        let buffer_point = self
            .display_map
            .display_pos_to_buffer_pos(DisplayPoint::new(top_row, 0));
        Some(ScrollAnchor {
            buffer_point,
            offset_in_row,
        })
    }

    fn restore_scroll_anchor(&mut self, anchor: ScrollAnchor) {
        let Some(line_height) = self.last_layout.as_ref().map(|layout| layout.line_height) else {
            return;
        };
        let top_row = self.display_map.buffer_pos_to_display_pos(anchor.buffer_point).row;
        let scroll_top = line_height * top_row as f32 + anchor.offset_in_row;
        let offset = self.scroll_handle.offset();
        self.scroll_handle
            .set_offset(Point::new(offset.x, -scroll_top));
    }
}

/// Appends "wrap_width_change lines=N ms=M" to ~/.mirai/timing.log for big texts.
fn log_wrap_width_change(lines: usize, elapsed: Duration) {
    use std::io::Write as _;
    if lines < MIN_LINES_TO_DEFER_WRAP {
        return;
    }
    let Some(home) = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")) else {
        return;
    };
    let path = std::path::Path::new(&home).join(".mirai").join("timing.log");
    if let Ok(mut file) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
        let _ = writeln!(file, "wrap_width_change lines={lines} ms={}", elapsed.as_millis());
    }
}
