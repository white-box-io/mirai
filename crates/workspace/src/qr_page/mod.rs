//! QR Studio page: controls on the left, the paper on the right. The model and exports live in the `qr_studio` crate.

mod actions;
mod canvas;
mod controls;
mod edit;
mod fields;
mod preview;
mod templates_menu;
mod top_bar;

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Instant;

use gpui_kit::component::input::{InputEvent, InputState, TextareaState};
use gpui_kit::component::{ActiveTheme as _, h_flex, v_flex};
use gpui_kit::*;
use qr_studio::document::Document;
use qr_studio::history::History;
use qr_studio::snap::{Handle, Snap};
use qr_studio::store::Store;

use fields::Field;

pub(crate) const PANEL_WIDTH: f32 = 300.;

#[derive(Clone, Copy)]
pub(super) enum DragKind {
    Move,
    Resize(Handle),
}

pub(super) struct Drag {
    pub id: u64,
    pub kind: DragKind,
    pub start_mouse: Point<Pixels>,
    pub start_frame: qr_studio::document::Frame,
    pub recorded: bool,
}

pub(crate) struct QrStudioView {
    document: Document,
    history: History,
    selected: Option<u64>,
    store: Store,
    design_id: Option<String>,
    design_name: String,
    version: u64,
    fields: HashMap<Field, Entity<InputState>>,
    batch_area: Entity<TextareaState>,
    preview: preview::Preview,
    zoom: Option<f32>,
    px_per_mm: f32,
    drag: Option<Drag>,
    guides: Snap,
    fonts: Arc<Vec<String>>,
    focus: FocusHandle,
    last_edit: Option<(Field, Instant)>,
    _subscriptions: Vec<Subscription>,
}

impl QrStudioView {
    pub(crate) fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let store = Store::standard();
        let mut subscriptions = Vec::new();
        let fields = fields::create_inputs(window, cx, &mut subscriptions);
        let batch_area = cx.new(|cx| TextareaState::new(window, cx).auto_grow(3, 8).placeholder("One link per line"));
        subscriptions.push(cx.subscribe_in(&batch_area, window, |this, area, event: &InputEvent, _, cx| {
            if matches!(event, InputEvent::Change) {
                let text = area.read(cx).value().to_string();
                this.set_batch_text(&text, cx);
            }
        }));
        let mut view = Self {
            document: Document::starter(),
            history: History::default(),
            selected: None,
            store,
            design_id: None,
            design_name: "Untitled".into(),
            version: 1,
            fields,
            batch_area,
            preview: preview::Preview::default(),
            zoom: None,
            px_per_mm: 2.0,
            drag: None,
            guides: Snap::default(),
            fonts: Arc::new(Vec::new()),
            focus: cx.focus_handle(),
            last_edit: None,
            _subscriptions: subscriptions,
        };
        view.selected = view.document.layers.first().map(|layer| layer.id);
        view.sync_fields(window, cx);
        view.load_fonts(cx);
        view
    }

    pub(crate) fn shown(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.focus, cx);
        cx.notify();
    }
}

impl Render for QrStudioView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        h_flex()
            .id("qr-studio-page")
            .key_context("QrStudio")
            .track_focus(&self.focus)
            .size_full()
            .bg(theme.background)
            .text_color(theme.foreground)
            .on_key_down(cx.listener(Self::on_key_down))
            .child(self.render_controls(window, cx))
            .child(v_flex().flex_1().min_w_0().h_full().child(self.render_top_bar(window, cx)).child(self.render_canvas(window, cx)))
    }
}

impl crate::MiraiWindow {
    pub(crate) fn open_qr_studio(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let view = match &self.qr_studio {
            Some(view) => view.clone(),
            None => {
                let view = cx.new(|cx| QrStudioView::new(window, cx));
                self.qr_studio = Some(view.clone());
                view
            }
        };
        self.page = crate::Page::QrStudio;
        view.update(cx, |view, cx| view.shown(window, cx));
        cx.notify();
    }
}
