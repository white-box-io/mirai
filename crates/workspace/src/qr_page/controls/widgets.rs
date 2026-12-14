//! Small pieces shared by the control sections: titled section, chips, colour swatches, labelled inputs.

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::Input;
use gpui_kit::component::{ActiveTheme as _, Selectable as _, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::qr_page::QrStudioView;
use crate::qr_page::fields::Field;

pub(super) const SWATCHES: [&str; 5] = ["#000000", "#1D4ED8", "#047857", "#B91C1C", "#6D28D9"];
pub(super) const PAGE_SWATCHES: [&str; 5] = ["#FFFFFF", "#F5F0E6", "#E5E7EB", "#111827", "#1D4ED8"];
const SWATCH_SIZE: f32 = 24.;

/// A titled block of controls with a hairline under it.
pub(super) fn section(title: &str, cx: &App) -> Div {
    let theme = cx.theme();
    v_flex().gap_2().px_3().py_3().border_b_1().border_color(theme.border).child(div().text_xs().font_weight(FontWeight::MEDIUM).text_color(theme.muted_foreground).child(title.to_string()))
}

pub(super) fn chip_row() -> Div {
    h_flex().flex_wrap().gap_1()
}

pub(super) fn chip(id: impl Into<SharedString>, label: impl Into<SharedString>, selected: bool) -> Button {
    Button::new(id.into()).ghost().xsmall().label(label).selected(selected)
}

pub(super) fn small_label(text: &str, cx: &App) -> Div {
    div().flex_none().w(px(64.)).text_xs().text_color(cx.theme().muted_foreground).child(text.to_string())
}

fn same_colour(left: &str, right: &str) -> bool {
    left.trim_start_matches('#').eq_ignore_ascii_case(right.trim_start_matches('#'))
}

impl QrStudioView {
    pub(super) fn text_input(&self, field: Field) -> Input {
        Input::new(&self.fields[&field]).small()
    }

    pub(super) fn labelled_input(&self, label: &str, field: Field, cx: &App) -> Div {
        h_flex().gap_2().items_center().child(small_label(label, cx)).child(div().flex_1().child(self.text_input(field)))
    }

    /// Five swatches and a hex box on one row, all 24 px tall and centred.
    pub(super) fn colour_row(&self, id: &'static str, field: Field, swatches: [&'static str; 5], cx: &mut Context<Self>) -> Div {
        let theme = cx.theme().clone();
        let current = self.field_value(field);
        let mut row = h_flex().h(px(SWATCH_SIZE)).gap_1().items_center();
        for hex in swatches {
            let selected = same_colour(&current, hex);
            let fill = qr_studio::colour::parse_hex(hex).map(|[red, green, blue]| rgb(u32::from(red) << 16 | u32::from(green) << 8 | u32::from(blue))).unwrap_or(rgb(0));
            row = row.child(
                div()
                    .id(SharedString::from(format!("{id}-{hex}")))
                    .flex_none()
                    .size(px(SWATCH_SIZE))
                    .bg(fill)
                    .border_1()
                    .border_color(if selected { theme.primary } else { theme.border })
                    .when(selected, |swatch| swatch.border_2())
                    .cursor_pointer()
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.apply_field(field, hex, cx);
                        this.sync_fields(window, cx);
                    })),
            );
        }
        row.child(div().flex_1().h(px(SWATCH_SIZE)).flex().items_center().child(Input::new(&self.fields[&field]).xsmall()))
    }
}
