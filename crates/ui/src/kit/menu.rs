//! Menu and popover surfaces of the v2 design (`_Memory/design-v2/frames/main-more`, `.moremenu` and `.mm-*`):
//! radius 12, a 1 px ring with a light top edge, 30 px rows, small muted headings, plain mono shortcuts.

use super::tokens::*;
use gpui_kit::component::{ActiveTheme as _, Icon, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

/// Every floating surface's edge: a light along the top, a 1 px ring and one deep shadow.
/// GPUI's blur is the gaussian's sigma, half of the CSS number.
pub fn menu_shadow(cx: &App) -> Vec<BoxShadow> {
    floating_shadow(12., 16., cx)
}

/// The same edge with the deeper shadow of a large picker or dialog (`0 16 40`).
pub fn dialog_edge_shadow(cx: &App) -> Vec<BoxShadow> {
    floating_shadow(16., 20., cx)
}

fn floating_shadow(offset_y: f32, sigma: f32, cx: &App) -> Vec<BoxShadow> {
    let palette = theme::palette(cx);
    let layer = |color: Hsla, y: f32, blur: f32, spread: f32, inset: bool| BoxShadow { color, offset: point(px(0.), px(y)), blur_radius: px(blur), spread_radius: px(spread), inset };
    vec![layer(palette.menu_line, 0., 0., 1., false), layer(palette.menu_shadow, offset_y, sigma, 0., false), layer(palette.menu_shine, 1., 0., 0., true)]
}

pub fn popover_surface(cx: &App) -> Div {
    v_flex().bg(surface(cx)).text_color(cx.theme().popover_foreground).rounded(radius_2xl()).overflow_hidden().shadow(menu_shadow(cx))
}

pub fn picker_surface(cx: &App) -> Div {
    v_flex().bg(surface(cx)).text_color(cx.theme().popover_foreground).rounded(corner(14.)).overflow_hidden().shadow(dialog_edge_shadow(cx))
}

/// The padded body inside a picker surface.
pub fn menu_body(density: PickerDensity) -> Div {
    v_flex().w_full().min_w_0().p(picker_metrics(density).body_padding)
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum MenuItemTone {
    Normal,
    Destructive,
}

pub struct MenuItem {
    pub id: SharedString,
    pub label: SharedString,
    pub icon: Option<gpui_kit::component::Icon>,
    pub shortcut: Option<SharedString>,
    pub tone: MenuItemTone,
    pub highlighted: bool,
    pub disabled: bool,
    pub has_submenu: bool,
}

impl MenuItem {
    pub fn new(id: impl Into<SharedString>, label: impl Into<SharedString>) -> Self {
        Self { id: id.into(), label: label.into(), icon: None, shortcut: None, tone: MenuItemTone::Normal, highlighted: false, disabled: false, has_submenu: false }
    }

    pub fn icon(mut self, icon: gpui_kit::component::Icon) -> Self {
        self.icon = Some(icon);
        self
    }

    pub fn shortcut(mut self, shortcut: impl Into<SharedString>) -> Self {
        self.shortcut = Some(shortcut.into());
        self
    }

    pub fn destructive(mut self) -> Self {
        self.tone = MenuItemTone::Destructive;
        self
    }

    pub fn highlighted(mut self, highlighted: bool) -> Self {
        self.highlighted = highlighted;
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub fn submenu(mut self) -> Self {
        self.has_submenu = true;
        self
    }

    pub fn render(self, density: PickerDensity, cx: &App) -> Stateful<Div> {
        let metrics = picker_metrics(density);
        let theme = cx.theme();
        let text_color = if self.tone == MenuItemTone::Destructive { theme.danger } else { theme.popover_foreground };
        let hover_fill = theme::palette(cx).menu_hover;
        let enabled = !self.disabled;
        h_flex()
            .id(self.id)
            .w_full()
            .min_h(metrics.option_min_height)
            .px(metrics.option_padding_x)
            .py(metrics.option_padding_y)
            .gap(metrics.option_gap)
            .items_center()
            .rounded(radius_picker_option())
            .text_size(text_ui(cx))
            .text_color(text_color)
            .when(self.highlighted, |item| item.bg(hover_fill))
            .when(self.disabled, |item| item.opacity(DISABLED_OPACITY))
            .when(enabled, |item| item.cursor_pointer().hover(move |hovered| hovered.bg(hover_fill)))
            .children(self.icon.map(|icon| Icon::new(icon).size(metrics.option_icon.min(ICON_16)).text_color(theme.muted_foreground)))
            .child(div().flex_1().min_w_0().truncate().child(self.label))
            .children(self.shortcut.map(|shortcut| div().flex_none().font_family(theme.mono_font_family.clone()).font_weight(FontWeight::MEDIUM).text_size(px(11.5)).text_color(placeholder(cx)).child(shortcut)))
            .when(self.has_submenu, |item| item.child(crate::mirai_icon("chevron-right").size(metrics.chevron_size).opacity(0.8)))
    }
}

pub fn menu_group_label(label: impl Into<SharedString>, density: PickerDensity, cx: &App) -> Div {
    div().px(picker_metrics(density).option_padding_x).pt(picker_metrics(density).section_padding_y).pb(px(4.)).text_size(px(11.5)).text_color(cx.theme().muted_foreground).child(label.into())
}

pub fn menu_separator(density: PickerDensity, cx: &App) -> Div {
    let metrics = picker_metrics(density);
    div().h(ONE_PX).mx(metrics.separator_margin_x).my(metrics.separator_margin_y).bg(theme::palette(cx).menu_line)
}
