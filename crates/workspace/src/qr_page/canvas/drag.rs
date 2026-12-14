//! Dragging an item to move it, or a corner handle to resize it. Snaps to centres and edges.

use gpui_kit::*;
use qr_studio::bounds::layer_frame;
use qr_studio::document::{Frame, LayerKind};
use qr_studio::snap::{Snap, resize_frame, snap_move};

use crate::qr_page::fields::Field;
use crate::qr_page::{Drag, DragKind, QrStudioView};

/// How close (in screen pixels) an item must come to a guide to snap to it.
const SNAP_PIXELS: f32 = 6.0;

impl QrStudioView {
    pub(in crate::qr_page) fn start_drag(&mut self, id: u64, kind: DragKind, position: Point<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.focus, cx);
        self.select(Some(id), window, cx);
        let Some(layer) = self.document.layer(id) else { return };
        if layer.locked {
            return;
        }
        let start_frame = Frame { height: layer_frame(layer).height, ..layer.frame };
        self.drag = Some(Drag { id, kind, start_mouse: position, start_frame, recorded: false });
    }

    pub(in crate::qr_page) fn drag_to(&mut self, position: Point<Pixels>, cx: &mut Context<Self>) {
        let Some(drag) = &self.drag else { return };
        let (id, kind, start_frame, recorded) = (drag.id, drag.kind, drag.start_frame, drag.recorded);
        let dx = f32::from(position.x - drag.start_mouse.x) / self.px_per_mm;
        let dy = f32::from(position.y - drag.start_mouse.y) / self.px_per_mm;
        if !recorded && dx.abs() < 0.2 && dy.abs() < 0.2 {
            return;
        }
        let is_qr = self.document.layer(id).is_some_and(|layer| matches!(layer.kind, LayerKind::Qr(_)));
        let (frame, guides) = match kind {
            DragKind::Move => {
                let proposed = Frame { x: start_frame.x + dx, y: start_frame.y + dy, ..start_frame };
                let snap = snap_move(&self.document, id, proposed, SNAP_PIXELS / self.px_per_mm);
                (Frame { x: proposed.x + snap.dx, y: proposed.y + snap.dy, ..proposed }, snap)
            }
            DragKind::Resize(handle) => (resize_frame(start_frame, handle, dx, dy, is_qr), Snap::default()),
        };
        if !recorded {
            self.history.record(&self.document);
            if let Some(drag) = self.drag.as_mut() {
                drag.recorded = true;
            }
        }
        if let Some(layer) = self.document.layer_mut(id) {
            layer.frame = frame;
        }
        self.guides = guides;
        self.last_edit = None;
        self.touch(cx);
    }

    pub(in crate::qr_page) fn end_drag(&mut self, cx: &mut Context<Self>) {
        if self.drag.take().is_some() {
            self.guides = Snap::default();
            cx.notify();
        }
    }

    pub(in crate::qr_page) fn focus_text_field(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(input) = self.fields.get(&Field::LayerText) {
            let handle = input.read(cx).focus_handle(cx);
            window.focus(&handle, cx);
        }
    }
}
