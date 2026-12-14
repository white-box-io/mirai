//! The layer list, top layer first. Drag the handle to reorder; hover for hide, lock, delete.

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{ActiveTheme as _, Selectable as _, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use ui::kit::tokens;

use super::widgets::section;
use crate::qr_page::QrStudioView;

/// What a layer row carries while it is dragged.
#[derive(Clone)]
struct DraggedLayer {
    position: usize,
    title: SharedString,
}

impl Render for DraggedLayer {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        div().px_3().py_1().text_sm().bg(theme.popover).text_color(theme.popover_foreground).border_1().border_color(theme.border).child(self.title.clone())
    }
}

impl QrStudioView {
    pub(super) fn render_layers_section(&mut self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let count = self.document.layers.len();
        let rows: Vec<AnyElement> = self.document.layers.iter().rev().enumerate().map(|(position, layer)| self.render_layer_row(position, layer, cx).into_any_element()).collect();
        let body = if rows.is_empty() { div().text_xs().text_color(cx.theme().muted_foreground).child("Nothing on the page yet.").into_any_element() } else { v_flex().children(rows).into_any_element() };
        section(&format!("Layers · {count}"), cx).child(body)
    }

    fn render_layer_row(&self, position: usize, layer: &qr_studio::document::Layer, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme().clone();
        let id = layer.id;
        let (hidden, locked) = (layer.hidden, layer.locked);
        let selected = self.selected == Some(id);
        let group = SharedString::from(format!("qr-layer-row-{id}"));
        let dragged = DraggedLayer { position, title: layer.name.clone().into() };
        let icon_button = |name: &'static str, icon: &'static str, tooltip: &'static str, on: bool| Button::new(SharedString::from(format!("{name}-{id}"))).ghost().with_size(px(22.)).icon(ui::mirai_icon(icon)).tooltip(tooltip).selected(on);
        h_flex()
            .id(SharedString::from(format!("qr-layer-row-{id}")))
            .group(group.clone())
            .h(px(28.))
            .gap_2()
            .px_1()
            .items_center()
            .cursor_pointer()
            .when(selected, |row| row.bg(tokens::secondary_fill(cx)))
            .when(!selected, |row| row.hover(|style| style.bg(tokens::row_hover(cx))))
            .drag_over::<DraggedLayer>(move |style, _, _, _| style.border_t_2().border_color(theme.primary))
            .on_drop(cx.listener(move |this, from: &DraggedLayer, _, cx| this.move_layer_in_list(from.position, position, cx)))
            .on_click(cx.listener(move |this, _, window, cx| this.select(Some(id), window, cx)))
            .child(
                div()
                    .id(SharedString::from(format!("qr-layer-grip-{id}")))
                    .flex_none()
                    .cursor_grab()
                    .text_color(cx.theme().muted_foreground)
                    .child(ui::mirai_icon("grip").small())
                    .on_drag(dragged, |dragged, _, _, cx| cx.new(|_| dragged.clone())),
            )
            .child(div().flex_none().w(px(42.)).text_xs().text_color(cx.theme().muted_foreground).child(layer.kind.type_label()))
            .child(div().flex_1().min_w_0().truncate().text_sm().when(hidden, |name| name.opacity(0.5)).child(layer.name.clone()))
            .child(
                h_flex()
                    .flex_none()
                    .gap_0p5()
                    .when(!(hidden || locked), |icons| icons.opacity(0.).group_hover(group.clone(), |style| style.opacity(1.)))
                    .child(icon_button("qr-hide", if hidden { "eye-off" } else { "eye" }, if hidden { "Show" } else { "Hide" }, hidden).on_click(cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        this.toggle_hidden(id, cx)
                    })))
                    .child(icon_button("qr-lock", "lock", if locked { "Unlock" } else { "Lock" }, locked).on_click(cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        this.toggle_locked(id, cx)
                    })))
                    .child(icon_button("qr-trash", "trash", "Delete", false).on_click(cx.listener(move |this, _, window, cx| {
                        cx.stop_propagation();
                        this.delete_layer(id, window, cx)
                    }))),
            )
    }
}
