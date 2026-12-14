//! Changing the design: every change goes through `edit`, which keeps undo and repaints.

use std::time::{Duration, Instant};

use gpui_kit::*;
use qr_studio::content::ContentKind;
use qr_studio::document::{Document, Frame, LayerKind, Layout, default_qr_kind, default_shape_kind, default_text_kind};

use super::QrStudioView;
use super::fields::Field;

const TYPING_MERGE: Duration = Duration::from_millis(900);

impl QrStudioView {
    /// Run a change. Undo gets one step per call.
    pub(super) fn edit(&mut self, cx: &mut Context<Self>, change: impl FnOnce(&mut Document)) {
        self.last_edit = None;
        self.apply_change(cx, change);
    }

    /// Like `edit`, but keystrokes in the same box within a moment share one undo step.
    pub(super) fn edit_field(&mut self, field: Field, cx: &mut Context<Self>, change: impl FnOnce(&mut Document)) {
        let before = self.document.clone();
        change(&mut self.document);
        if self.document == before {
            return;
        }
        let merge = self.last_edit.is_some_and(|(last_field, at)| last_field == field && at.elapsed() < TYPING_MERGE);
        if !merge {
            self.history.record(&before);
        }
        self.last_edit = Some((field, Instant::now()));
        self.touch(cx);
    }

    fn apply_change(&mut self, cx: &mut Context<Self>, change: impl FnOnce(&mut Document)) {
        let before = self.document.clone();
        change(&mut self.document);
        if self.document != before {
            self.history.record(&before);
            self.touch(cx);
        }
    }

    /// The design changed: repaint the preview.
    pub(super) fn touch(&mut self, cx: &mut Context<Self>) {
        self.version += 1;
        cx.notify();
    }

    pub(super) fn select(&mut self, id: Option<u64>, window: &mut Window, cx: &mut Context<Self>) {
        if self.selected != id {
            self.selected = id;
            self.sync_fields(window, cx);
            cx.notify();
        }
    }

    pub(super) fn undo(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(previous) = self.history.undo(&self.document) {
            self.replace_document(previous, window, cx);
        }
    }

    pub(super) fn redo(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(next) = self.history.redo(&self.document) {
            self.replace_document(next, window, cx);
        }
    }

    fn replace_document(&mut self, document: Document, window: &mut Window, cx: &mut Context<Self>) {
        self.document = document;
        if self.selected.is_some_and(|id| self.document.layer(id).is_none()) {
            self.selected = None;
        }
        self.sync_fields(window, cx);
        self.sync_batch_area(window, cx);
        self.touch(cx);
    }

    /// Load a whole design (template or saved). Starts a fresh undo history.
    pub(super) fn load_document(&mut self, document: Document, window: &mut Window, cx: &mut Context<Self>) {
        self.document = document;
        self.history.clear();
        self.selected = self.document.layers.first().map(|layer| layer.id);
        self.sync_fields(window, cx);
        self.sync_batch_area(window, cx);
        self.touch(cx);
    }

    fn sync_batch_area(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let wanted = self.document.batch.join("\n");
        if self.batch_area.read(cx).value().as_ref() != wanted {
            self.batch_area.update(cx, |area, cx| area.set_value(wanted, window, cx));
        }
    }

    pub(super) fn add_layer(&mut self, kind: LayerKind, frame: Frame, window: &mut Window, cx: &mut Context<Self>) {
        let mut new_id = 0;
        self.edit(cx, |document| new_id = document.add_layer(kind, frame));
        self.select(Some(new_id), window, cx);
        self.sync_fields(window, cx);
    }

    fn centred_frame(&self, width: f32, height: f32) -> Frame {
        let (design_width, design_height) = self.document.design_size();
        Frame::new((design_width - width) / 2.0, (design_height - height) / 2.0, width.min(design_width), height.min(design_height))
    }

    pub(super) fn add_text(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (design_width, _) = self.document.design_size();
        let width = design_width * 0.7;
        let frame = self.centred_frame(width, 12.0);
        self.add_layer(default_text_kind("Your text"), frame, window, cx);
    }

    pub(super) fn add_shape(&mut self, kind: qr_studio::document::ShapeKind, window: &mut Window, cx: &mut Context<Self>) {
        let (design_width, _) = self.document.design_size();
        let side = design_width * 0.3;
        let frame = if kind == qr_studio::document::ShapeKind::Line { self.centred_frame(design_width * 0.5, 1.0) } else { self.centred_frame(side, side) };
        self.add_layer(default_shape_kind(kind), frame, window, cx);
    }

    pub(super) fn add_qr(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (design_width, design_height) = self.document.design_size();
        let side = design_width.min(design_height) * 0.5;
        let frame = self.centred_frame(side, side);
        self.add_layer(default_qr_kind(), frame, window, cx);
    }

    pub(super) fn delete_selected(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(id) = self.selected {
            self.delete_layer(id, window, cx);
        }
    }

    pub(super) fn delete_layer(&mut self, id: u64, window: &mut Window, cx: &mut Context<Self>) {
        self.edit(cx, |document| document.remove_layer(id));
        if self.selected == Some(id) {
            self.select(None, window, cx);
        }
    }

    pub(super) fn duplicate_selected(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(id) = self.selected else { return };
        let mut copy = None;
        self.edit(cx, |document| copy = document.duplicate_layer(id));
        self.select(copy, window, cx);
    }

    pub(super) fn nudge_selected(&mut self, dx: f32, dy: f32, cx: &mut Context<Self>) {
        let Some(id) = self.selected else { return };
        self.edit_field(Field::QrSize, cx, move |document| {
            if let Some(layer) = document.layer_mut(id).filter(|layer| !layer.locked) {
                layer.frame.x += dx;
                layer.frame.y += dy;
            }
        });
    }

    pub(super) fn toggle_hidden(&mut self, id: u64, cx: &mut Context<Self>) {
        self.edit(cx, |document| {
            if let Some(layer) = document.layer_mut(id) {
                layer.hidden = !layer.hidden;
            }
        });
    }

    pub(super) fn toggle_locked(&mut self, id: u64, cx: &mut Context<Self>) {
        self.edit(cx, |document| {
            if let Some(layer) = document.layer_mut(id) {
                layer.locked = !layer.locked;
            }
        });
    }

    /// Layers are listed top first, so list position p is stack index len-1-p.
    pub(super) fn move_layer_in_list(&mut self, from_position: usize, to_position: usize, cx: &mut Context<Self>) {
        let count = self.document.layers.len();
        if from_position >= count || to_position >= count || from_position == to_position {
            return;
        }
        self.edit(cx, |document| document.move_layer(count - 1 - from_position, count - 1 - to_position));
    }

    pub(super) fn set_content_kind(&mut self, kind: ContentKind, window: &mut Window, cx: &mut Context<Self>) {
        let Some(id) = self.qr_target() else {
            self.add_qr(window, cx);
            return;
        };
        self.edit(cx, move |document| {
            if let Some(LayerKind::Qr(qr)) = document.layer_mut(id).map(|layer| &mut layer.kind) {
                if qr.content.kind() != kind {
                    qr.content = kind.empty();
                }
            }
        });
        self.sync_fields(window, cx);
    }

    pub(super) fn set_layout(&mut self, layout: Layout, window: &mut Window, cx: &mut Context<Self>) {
        self.edit(cx, move |document| {
            let old_size = document.design_size();
            document.layout = layout;
            fit_layers_into_design(document, old_size);
        });
        self.sync_fields(window, cx);
    }

    pub(super) fn set_batch_text(&mut self, text: &str, cx: &mut Context<Self>) {
        let links = qr_studio::batch::parse_links(text);
        if links == self.document.batch {
            return;
        }
        self.edit_field(Field::DesignName, cx, move |document| {
            let old_size = document.design_size();
            qr_studio::batch::apply_batch(document, &links.join("\n"));
            fit_layers_into_design(document, old_size);
        });
    }
}

/// After the design area changes size, scale the layers down with it and keep them inside.
fn fit_layers_into_design(document: &mut Document, old_size: (f32, f32)) {
    let (width, height) = document.design_size();
    let scale = (width / old_size.0).min(height / old_size.1).min(1.0);
    for layer in &mut document.layers {
        if scale < 1.0 {
            layer.frame = Frame::new(layer.frame.x * scale, layer.frame.y * scale, layer.frame.width * scale, layer.frame.height * scale);
            if let LayerKind::Text(text) = &mut layer.kind {
                text.size_pt = (text.size_pt * scale).max(4.0);
            }
        }
        layer.frame.width = layer.frame.width.min(width);
        layer.frame.height = layer.frame.height.min(height);
        layer.frame.x = layer.frame.x.clamp(0.0, (width - layer.frame.width).max(0.0));
        layer.frame.y = layer.frame.y.clamp(0.0, (height - layer.frame.height).max(0.0));
    }
}
