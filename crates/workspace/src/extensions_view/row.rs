//! One row of the extension list, as VS Code draws it: the icon, the name with downloads and rating (or the
//! installed version), one line of description, the publisher, and the row's action.

use gpui_kit::component::button::Button;
use gpui_kit::component::{Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::ExtensionsView;
use crate::drawer::meta_text;

pub(super) const ICON_SIZE: Pixels = px(42.);
const ROW_HEIGHT: Pixels = px(72.);

#[derive(Clone)]
pub(super) struct RowData {
    pub id: String,
    pub name: String,
    pub description: String,
    pub publisher: String,
    pub verified: bool,
    pub version: String,
    pub downloads: Option<u64>,
    pub rating: Option<f64>,
    pub icon_url: Option<String>,
    pub installed: bool,
    pub disabled: bool,
    pub update: Option<String>,
}

pub(super) fn format_count(count: u64) -> String {
    match count {
        0..=999 => count.to_string(),
        1_000..=999_999 => format!("{:.1}K", count as f64 / 1_000.0),
        _ => format!("{:.1}M", count as f64 / 1_000_000.0),
    }
}

/// A square with the first letter, for extensions without an icon.
pub(super) fn letter_icon(name: &str, size: Pixels, cx: &App) -> AnyElement {
    let letter = name.chars().next().map(|c| c.to_uppercase().to_string()).unwrap_or_default();
    div()
        .size(size)
        .flex_none()
        .rounded(ui::kit::tokens::radius_md())
        .bg(::theme::palette(cx).field)
        .flex()
        .items_center()
        .justify_center()
        .text_color(::theme::palette(cx).text_muted)
        .text_size(size * 0.45)
        .child(letter)
        .into_any_element()
}

impl ExtensionsView {
    pub(super) fn render_row(&mut self, row: RowData, cx: &mut Context<Self>) -> AnyElement {
        let palette = ::theme::palette(cx);
        let selected = self.selected.as_ref().is_some_and(|detail| detail.id.eq_ignore_ascii_case(&row.id));
        let icon = match self.icon_for(&row.id, row.icon_url.as_deref(), cx) {
            Some(path) => img(path).size(ICON_SIZE).flex_none().into_any_element(),
            None => letter_icon(&row.name, ICON_SIZE, cx),
        };
        let meta = if row.installed {
            h_flex().gap_1().child(meta_text(format!("v{}", row.version), cx)).into_any_element()
        } else {
            h_flex()
                .gap_2()
                .text_size(ui::kit::tokens::text_ui_sm(cx))
                .text_color(palette.text_muted)
                .when_some(row.downloads, |meta, downloads| meta.child(format!("⤓ {}", format_count(downloads))))
                .when_some(row.rating.filter(|rating| *rating > 0.), |meta, rating| meta.child(format!("★ {rating:.1}")))
                .into_any_element()
        };
        let publisher = h_flex()
            .gap_1()
            .min_w_0()
            .items_center()
            .text_size(ui::kit::tokens::text_ui_sm(cx))
            .text_color(palette.text_muted)
            .child(div().truncate().child(row.publisher.clone()))
            .when(row.verified, |line| line.child(div().text_color(palette.text_soft).child("✓")));
        let id = row.id.clone();
        h_flex()
            .id(SharedString::from(format!("ext-row-{}", row.id)))
            .h(ROW_HEIGHT)
            .w_full()
            .flex_none()
            .px(px(8.))
            .gap_2p5()
            .items_center()
            .rounded(ui::kit::tokens::radius_md())
            .cursor_pointer()
            .when(row.disabled, |line| line.opacity(0.55))
            .when(selected, |line| line.bg(palette.active))
            .when(!selected, |line| line.hover(move |line| line.bg(palette.hover)))
            .child(icon)
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .gap_0p5()
                    .child(
                        h_flex()
                            .gap_2()
                            .min_w_0()
                            .justify_between()
                            .child(div().min_w_0().truncate().text_size(ui::kit::tokens::text_ui(cx)).font_weight(if selected { FontWeight::MEDIUM } else { FontWeight::NORMAL }).text_color(palette.text).child(row.name.clone()))
                            .child(meta),
                    )
                    .child(div().truncate().text_size(ui::kit::tokens::text_ui_sm(cx)).text_color(palette.text_soft).child(row.description.clone()))
                    .child(h_flex().gap_2().min_w_0().justify_between().child(publisher).child(self.render_row_action(&row, cx))),
            )
            .on_click(cx.listener(move |this, _, _, cx| this.select(id.clone(), cx)))
            .into_any_element()
    }

    fn render_row_action(&self, row: &RowData, cx: &mut Context<Self>) -> AnyElement {
        let button_id = SharedString::from(format!("ext-row-action-{}", row.id));
        if self.is_busy(&row.id) {
            let label = if row.installed { "Working…" } else { "Installing…" };
            return div().text_size(ui::kit::tokens::text_ui_sm(cx)).text_color(::theme::palette(cx).text_muted).child(label).into_any_element();
        }
        let id = row.id.clone();
        if let Some(version) = row.update.clone() {
            return Button::new(button_id)
                .outline()
                .xsmall()
                .label("Update")
                .tooltip(format!("Update to v{version}"))
                .on_click(cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    this.install_vscode(id.clone(), cx);
                }))
                .into_any_element();
        }
        if row.installed {
            let label = if row.disabled { "Disabled" } else { "" };
            return div().text_size(ui::kit::tokens::text_ui_sm(cx)).text_color(::theme::palette(cx).text_muted).child(label).into_any_element();
        }
        Button::new(button_id)
            .outline()
            .xsmall()
            .label("Install")
            .on_click(cx.listener(move |this, _, _, cx| {
                cx.stop_propagation();
                this.install_vscode(id.clone(), cx);
            }))
            .into_any_element()
    }
}
