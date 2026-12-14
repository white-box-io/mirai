//! The paper: the preview picture, a hit area per layer, corner handles and snap guides.

mod drag;
mod keys;

use std::sync::atomic::{AtomicU32, Ordering};

use gpui_kit::component::{ActiveTheme as _, h_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use qr_studio::bounds::layer_frame;
use qr_studio::document::{Frame, Layer, LayerKind};
use qr_studio::snap::Handle;

use super::{DragKind, QrStudioView};

static CANVAS_WIDTH: AtomicU32 = AtomicU32::new(0);
static CANVAS_HEIGHT: AtomicU32 = AtomicU32::new(0);

const PAGE_MARGIN: f32 = 40.;
const HANDLE_SIZE: f32 = 9.;
const MM_TO_CSS_PX: f32 = 96.0 / 25.4;

/// Measures the canvas area so "fit" can pick a zoom, and repaints once when the size is first known.
fn size_probe() -> impl IntoElement {
    canvas(
        |bounds, window, _| {
            let (width, height) = (f32::from(bounds.size.width), f32::from(bounds.size.height));
            let old_width = f32::from_bits(CANVAS_WIDTH.swap(width.to_bits(), Ordering::Relaxed));
            let old_height = f32::from_bits(CANVAS_HEIGHT.swap(height.to_bits(), Ordering::Relaxed));
            if (old_width - width).abs() > 1.0 || (old_height - height).abs() > 1.0 {
                window.refresh();
            }
        },
        |_, _, _, _| {},
    )
    .absolute()
    .size_full()
}

fn canvas_size() -> (f32, f32) {
    (f32::from_bits(CANVAS_WIDTH.load(Ordering::Relaxed)), f32::from_bits(CANVAS_HEIGHT.load(Ordering::Relaxed)))
}

const CORNERS: [(Handle, bool, bool); 4] = [(Handle::TopLeft, true, true), (Handle::TopRight, false, true), (Handle::BottomLeft, true, false), (Handle::BottomRight, false, false)];

impl QrStudioView {
    pub(super) fn render_canvas(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme().clone();
        let (page_width_mm, page_height_mm) = self.document.page.dimensions_mm();
        let (area_width, area_height) = canvas_size();
        let fit = if area_width > 0.0 { ((area_width - 2.0 * PAGE_MARGIN) / (page_width_mm * MM_TO_CSS_PX)).min((area_height - 2.0 * PAGE_MARGIN) / (page_height_mm * MM_TO_CSS_PX)) } else { 0.5 };
        let zoom = self.zoom.unwrap_or(fit).clamp(0.05, 6.0);
        self.px_per_mm = zoom * MM_TO_CSS_PX;
        let (page_width, page_height) = (page_width_mm * self.px_per_mm, page_height_mm * self.px_per_mm);
        let wanted = ((page_width * window.scale_factor()).ceil() as u32).clamp(300, 3200).div_ceil(100) * 100;
        self.ensure_preview(wanted, window, cx);

        let picture = match &self.preview.image {
            Some(image) => img(image.clone()).absolute().size_full().object_fit(ObjectFit::Fill).into_any_element(),
            None => div().into_any_element(),
        };
        let page = div()
            .relative()
            .flex_none()
            .w(px(page_width))
            .h(px(page_height))
            .bg(rgb(0xffffff))
            .shadow_lg()
            .child(picture)
            .children(self.document.layers.iter().filter(|layer| !layer.hidden).map(|layer| self.render_layer_hit_area(layer, cx)))
            .children(self.render_guides(cx));
        div()
            .id("qr-canvas")
            .relative()
            .flex_1()
            .min_w_0()
            .h_full()
            .bg(theme.muted)
            .child(size_probe())
            .child(h_flex().size_full().overflow_hidden().justify_center().items_center().child(page))
            .on_mouse_down(MouseButton::Left, cx.listener(|this, _, window, cx| {
                window.focus(&this.focus, cx);
                this.select(None, window, cx);
            }))
            .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, _, cx| this.drag_to(event.position, cx)))
            .on_mouse_up(MouseButton::Left, cx.listener(|this, _, _, cx| this.end_drag(cx)))
            .on_mouse_up_out(MouseButton::Left, cx.listener(|this, _, _, cx| this.end_drag(cx)))
    }

    /// Where a design-area frame sits on the paper, in pixels.
    fn paper_rect(&self, frame: Frame) -> (f32, f32, f32, f32) {
        let (origin_x, origin_y) = self.document.design_origin();
        let scale = self.px_per_mm;
        ((origin_x + frame.x) * scale, (origin_y + frame.y) * scale, frame.width * scale, frame.height * scale)
    }

    fn render_layer_hit_area(&self, layer: &Layer, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme().clone();
        let id = layer.id;
        let selected = self.selected == Some(id);
        let (left, top, width, height) = self.paper_rect(layer_frame(layer));
        let is_text = matches!(layer.kind, LayerKind::Text(_));
        let locked = layer.locked;
        div()
            .id(("qr-layer", id))
            .absolute()
            .left(px(left))
            .top(px(top))
            .w(px(width))
            .h(px(height))
            .border_1()
            .border_color(if selected { theme.primary } else { theme.primary.opacity(0.0) })
            .when(!selected, |hit| hit.hover(move |style| style.border_color(theme.primary.opacity(0.5))))
            .when(!locked, |hit| hit.cursor_move())
            .on_mouse_down(MouseButton::Left, cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                cx.stop_propagation();
                this.start_drag(id, DragKind::Move, event.position, window, cx);
                if event.click_count == 2 && is_text {
                    this.focus_text_field(window, cx);
                }
            }))
            .when(selected && !locked, |hit| hit.children(CORNERS.map(|(handle, left_side, top_side)| self.render_handle(id, handle, left_side, top_side, cx))))
    }

    fn render_handle(&self, id: u64, handle: Handle, left_side: bool, top_side: bool, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme().clone();
        let offset = -(HANDLE_SIZE / 2.0) - 1.0;
        div()
            .id(("qr-handle", id * 4 + handle as u64))
            .absolute()
            .size(px(HANDLE_SIZE))
            .when(left_side, |handle| handle.left(px(offset)))
            .when(!left_side, |handle| handle.right(px(offset)))
            .when(top_side, |handle| handle.top(px(offset)))
            .when(!top_side, |handle| handle.bottom(px(offset)))
            .bg(rgb(0xffffff))
            .border_1()
            .border_color(theme.primary)
            .cursor_crosshair()
            .on_mouse_down(MouseButton::Left, cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                cx.stop_propagation();
                this.start_drag(id, DragKind::Resize(handle), event.position, window, cx);
            }))
    }

    fn render_guides(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let colour = cx.theme().primary;
        let (width_mm, height_mm) = self.document.page.dimensions_mm();
        let (origin_x, origin_y) = self.document.design_origin();
        let scale = self.px_per_mm;
        let mut lines = Vec::new();
        for guide in &self.guides.vertical_guides {
            lines.push(div().absolute().left(px((origin_x + guide) * scale)).top(px(0.)).w(px(1.)).h(px(height_mm * scale)).bg(colour).into_any_element());
        }
        for guide in &self.guides.horizontal_guides {
            lines.push(div().absolute().top(px((origin_y + guide) * scale)).left(px(0.)).h(px(1.)).w(px(width_mm * scale)).bg(colour).into_any_element());
        }
        lines
    }
}
