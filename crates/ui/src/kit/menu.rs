//! Synara menu and popover surfaces (`menu.tsx`, `popover.tsx`, `composerPickerStyles.ts`, `--picker-*` in index.css).
//! Popover: `border border-border bg-popover/70 rounded-2xl shadow-xl`.
//! Picker panel: same plus `rounded-[0.875rem]` and the composer soft shadow; body `p-[--picker-menu-body-p]`.
//! Option: `flex items-center rounded-[0.625rem] text-ui min-h px py gap data-highlighted:bg-button-secondary-hover`.
//! Group label: `px-2 py-1.5 font-normal text-ui leading-snug text-muted-foreground` with `py: --picker-section-py`.
//! Separator: `h-px bg-border` with `my/mx` from `--picker-separator-*`. Shortcut: `ms-auto text-ui-xs tracking-widest
//! text-muted-foreground/72`. Destructive item: `text-destructive`.

use super::tokens::*;
use gpui_kit::component::{ActiveTheme as _, Icon, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

pub fn popover_surface(cx: &App) -> Div {
    v_flex().bg(surface(cx)).text_color(cx.theme().popover_foreground).border_1().border_color(border(cx)).rounded(radius_2xl()).overflow_hidden().shadow(shadow_xl())
}

pub fn picker_surface(cx: &App) -> Div {
    v_flex().bg(surface(cx)).text_color(cx.theme().popover_foreground).border_1().border_color(border(cx)).rounded(radius_picker_panel()).overflow_hidden().shadow(composer_surface_shadow(cx))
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
        let text_color = if self.tone == MenuItemTone::Destructive { theme.danger } else { foreground(cx) };
        let hover_fill = secondary_fill_hover(cx);
        let enabled = !self.disabled;
        h_flex()
            .id(self.id)
            .w_full()
            .min_h(metrics.option_min_height)
            .my(ONE_PX)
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
            .children(self.icon.map(|icon| Icon::new(icon).size(metrics.option_icon.min(ICON_16)).opacity(ICON_OPACITY)))
            .child(div().flex_1().min_w_0().truncate().child(self.label))
            .children(self.shortcut.map(|shortcut| div().flex_none().text_size(text_ui_xs(cx)).text_color(placeholder(cx)).child(shortcut)))
            .when(self.has_submenu, |item| item.child(crate::mirai_icon("chevron-right").size(metrics.chevron_size).opacity(0.8)))
    }
}

pub fn menu_group_label(label: impl Into<SharedString>, density: PickerDensity, cx: &App) -> Div {
    div().px_2().py(picker_metrics(density).section_padding_y).text_size(text_ui(cx)).text_color(cx.theme().muted_foreground).child(label.into())
}

pub fn menu_separator(density: PickerDensity, cx: &App) -> Div {
    let metrics = picker_metrics(density);
    div().h(ONE_PX).mx(metrics.separator_margin_x).my(metrics.separator_margin_y).bg(border(cx))
}
