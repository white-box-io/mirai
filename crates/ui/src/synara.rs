//! Synara-style building blocks, drawn natively: the picker row, the popover surface and the
//! chat message. Sizes and colours follow the Synara app (`apps/web/src/index.css`), and all
//! colours come from the active theme, so "Synara Light/Dark" gives the exact look.

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::text::TextView;
use gpui_kit::component::{ActiveTheme as _, Icon, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::kit::tokens::{radius_2xl, radius_lg, radius_sm};

/// Synara's option row height (`--picker-option-min-h: 1.75rem`).
pub const ROW_HEIGHT: Pixels = px(28.);
/// Two-line rows (account name + email).
pub const ROW_HEIGHT_TALL: Pixels = px(40.);
fn row_radius() -> Pixels {
    radius_lg()
}
const ACTION_BUTTON: Pixels = px(24.);

/// Synara text-ui: the theme font size (13 px with the Synara theme).
pub fn ui_size(cx: &App) -> Pixels {
    cx.theme().font_size
}

/// Synara text-ui-xs: 0.84 of the UI size (11 px).
pub fn ui_xs_size(cx: &App) -> Pixels {
    (cx.theme().font_size * 0.84).round()
}

/// Synara text-ui-lg: 1.08 of the UI size (14 px). Thread titles in the sidebar.
pub fn ui_lg_size(cx: &App) -> Pixels {
    (cx.theme().font_size * 1.08).round()
}

/// Synara text-ui-timestamp: 0.72 of the UI size, at least 9 px.
pub fn ui_timestamp_size(cx: &App) -> Pixels {
    (cx.theme().font_size * 0.72).round().max(px(9.))
}

/// Synara text-ui-sm: 0.92 of the UI size (12 px). Composer chips.
pub fn ui_sm_size(cx: &App) -> Pixels {
    (cx.theme().font_size * 0.92).round()
}

/// Widest the transcript and the composer grow (`46rem`).
pub const CHAT_MAX_WIDTH: Pixels = px(736.);
/// Composer surface corner radius (`1.2rem`).
pub fn composer_radius() -> Pixels {
    radius_2xl()
}
/// Corner radius of the inset block that holds the panels: square, like the rest of the layout.
pub const INSET_RADIUS: Pixels = px(0.);
/// Gap between the inset block and the window's right and bottom edges.
pub const INSET_GAP: Pixels = px(3.);
/// Composer chip height.
pub const CHIP_HEIGHT: Pixels = px(28.);

/// Background of the title band, the left rail and the status bar.
pub fn shell_bg(cx: &App) -> Hsla {
    cx.theme().sidebar
}

/// Hairline for the inset block and the composer: black 10% in light, white 9% in dark.
pub fn hairline(theme: &gpui_kit::component::theme::Theme) -> Hsla {
    if theme.mode.is_dark() { white().opacity(0.09) } else { black().opacity(0.10) }
}

/// `hairline` for the active theme.
pub fn inset_border(cx: &App) -> Hsla {
    hairline(cx.theme())
}

/// A composer chip: capsule, 28 px high, muted 12 px text, quiet hover fill, no border.
pub fn composer_chip(id: impl Into<SharedString>, label: impl Into<SharedString>, icon: Option<gpui_kit::component::Icon>, window: &mut Window, cx: &mut App) -> Stateful<Div> {
    let id = id.into();
    let hover_layer = hover_fade(id.clone(), cx.theme().secondary, radius_lg(), window, cx);
    let (muted, foreground) = (cx.theme().muted_foreground, cx.theme().foreground);
    h_flex()
        .id(id)
        .relative()
        .h(CHIP_HEIGHT)
        .flex_none()
        .px(px(10.))
        .gap(px(6.))
        .items_center()
        .rounded(radius_lg())
        .text_size(ui_sm_size(cx))
        .text_color(muted)
        .cursor_pointer()
        .hover(move |chip| chip.text_color(foreground))
        .child(hover_layer)
        .children(icon.map(|icon| Icon::new(icon).size(px(14.))))
        .child(label.into())
}

/// Sidebar thread rows start their glyph here (`pl-8`).
pub const SIDEBAR_THREAD_INDENT: Pixels = px(32.);
/// Space between sidebar rows (`gap-0.5`).
pub const SIDEBAR_ROW_GAP: Pixels = px(2.);
/// Space between project groups (`gap-3`).
pub const SIDEBAR_GROUP_GAP: Pixels = px(12.);

/// A 28 px sidebar row (project header, thread, nav item): radius 6, hover fade, quiet selected fill.
pub fn sidebar_row(id: impl Into<SharedString>, selected: bool, window: &mut Window, cx: &mut App) -> Stateful<Div> {
    let id = id.into();
    let hover_layer = (!selected).then(|| hover_fade(id.clone(), cx.theme().list_hover, row_radius(), window, cx));
    let theme = cx.theme();
    h_flex()
        .id(id)
        .relative()
        .w_full()
        .h(ROW_HEIGHT)
        .flex_none()
        .px_2()
        .gap_2()
        .items_center()
        .rounded(row_radius())
        .text_size(ui_size(cx))
        .cursor_pointer()
        .when(selected, |row| row.bg(theme.sidebar_accent))
        .children(hover_layer)
}

/// Quiet section label ("Threads", "Today"): text-ui, muted, normal weight.
pub fn section_label(label: impl Into<SharedString>, cx: &App) -> Div {
    div().text_size(ui_size(cx)).text_color(cx.theme().muted_foreground).child(label.into())
}

/// How ready an account is; drawn as a small dot.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Status {
    Ready,
    Limited,
    SignIn,
    Checking,
}

/// One row of a picker column: agent, account or model.
pub struct PickerRow {
    pub id: SharedString,
    pub title: SharedString,
    pub subtitle: Option<SharedString>,
    pub leading: Option<AnyElement>,
    pub status: Option<Status>,
    /// Right side text: "11/11", "resets 3h", "Ctrl 1".
    pub hint: Option<SharedString>,
    pub selected: bool,
    pub dimmed: bool,
}

impl PickerRow {
    pub fn new(id: impl Into<SharedString>, title: impl Into<SharedString>) -> Self {
        Self { id: id.into(), title: title.into(), subtitle: None, leading: None, status: None, hint: None, selected: false, dimmed: false }
    }

    pub fn subtitle(mut self, subtitle: impl Into<SharedString>) -> Self {
        self.subtitle = Some(subtitle.into());
        self
    }

    pub fn leading(mut self, leading: impl IntoElement) -> Self {
        self.leading = Some(leading.into_any_element());
        self
    }

    pub fn status(mut self, status: Status) -> Self {
        self.status = Some(status);
        self
    }

    pub fn hint(mut self, hint: impl Into<SharedString>) -> Self {
        self.hint = Some(hint.into());
        self
    }

    pub fn selected(mut self, selected: bool) -> Self {
        self.selected = selected;
        self
    }

    pub fn dimmed(mut self, dimmed: bool) -> Self {
        self.dimmed = dimmed;
        self
    }

    /// The row, ready for `.on_click(...)`.
    pub fn render(self, window: &mut Window, cx: &mut App) -> Stateful<Div> {
        let hover_layer = (!self.selected).then(|| hover_fade(self.id.clone(), cx.theme().list_hover, row_radius(), window, cx));
        let theme = cx.theme();
        let height = if self.subtitle.is_some() { ROW_HEIGHT_TALL } else { ROW_HEIGHT };
        let title_color = if self.dimmed { theme.muted_foreground } else { theme.foreground };
        let text = v_flex()
            .flex_1()
            .min_w_0()
            .child(div().truncate().text_color(title_color).child(self.title))
            .children(self.subtitle.map(|subtitle| div().truncate().text_size(ui_xs_size(cx)).text_color(theme.muted_foreground).child(subtitle)));
        h_flex()
            .id(self.id)
            .w_full()
            .h(height)
            .flex_none()
            .px_2()
            .gap_2()
            .items_center()
            .rounded(row_radius())
            .text_size(ui_size(cx))
            .cursor_pointer()
            .relative()
            .when(self.selected, |row| row.bg(theme.list_active))
            .children(hover_layer)
            .children(self.leading)
            .child(text)
            .children(self.hint.or_else(|| self.status.and_then(status_text).map(SharedString::from)).filter(|hint| !hint.is_empty()).map(|hint| div().flex_none().text_size(ui_xs_size(cx)).text_color(theme.muted_foreground).child(hint)))
    }
}

/// Synara's hover/open fade (`transition-colors`, ~120 ms).
pub const FADE: std::time::Duration = std::time::Duration::from_millis(120);

/// Remembers whether a row is hovered, and whether it ever was (no fade-out on first paint).
#[derive(Default)]
struct HoverState {
    hovered: bool,
    touched: bool,
}

/// A background layer that fades in on hover and out on leave. Put it first inside a
/// `.relative()` parent; it fills the parent and tracks hover itself.
pub fn hover_fade(id: SharedString, color: Hsla, radius: Pixels, window: &mut Window, cx: &mut App) -> AnyElement {
    let state = window.use_keyed_state(SharedString::from(format!("{id}-hover")), cx, |_, _| HoverState::default());
    let HoverState { hovered, touched } = *state.read(cx);
    let layer = div()
        .id(SharedString::from(format!("{id}-hover-layer")))
        .absolute()
        .inset_0()
        .rounded(radius)
        .on_hover(move |is_hovered, _, cx| {
            state.update(cx, |state, cx| {
                state.hovered = *is_hovered;
                state.touched = true;
                cx.notify();
            })
        });
    if !touched {
        return layer.into_any_element();
    }
    fade(layer.bg(color), format!("{id}-fade-{hovered}"), hovered)
}

/// Fades an element in (`show`) or out over `FADE`. Change the key when `show` flips so it replays.
pub fn fade<E: Styled + IntoElement + 'static>(element: E, key: impl Into<SharedString>, show: bool) -> AnyElement {
    element
        .with_animation(ElementId::Name(key.into()), Animation::new(FADE).with_easing(ease_out_quint()), move |element, delta| {
            element.opacity(if show { delta } else { 1. - delta })
        })
        .into_any_element()
}

/// Status shown as plain text; a ready account shows nothing.
fn status_text(status: Status) -> Option<&'static str> {
    match status {
        Status::Ready => None,
        Status::Limited => Some("Limited"),
        Status::SignIn => Some("Sign in"),
        Status::Checking => Some("Checking"),
    }
}

/// Same-height stand-in for a row while its data loads: no jump when the real row arrives.
pub fn skeleton_row(index: usize, cx: &App) -> Div {
    let width = if index % 3 == 0 { px(112.) } else { px(160.) };
    h_flex().h(ROW_HEIGHT).flex_none().px_2().items_center().child(crate::animation_gate::animate_while_active(
        div().h(px(10.)).w(width).rounded(radius_sm()).bg(cx.theme().muted_foreground.opacity(0.14)),
        SharedString::from(format!("skeleton-{index}")),
        1400,
        |bar, delta| bar.opacity(0.55 + 0.45 * (1. - (delta * std::f32::consts::TAU).cos()) / 2.),
    ))
}

/// Quiet label above a column ("Agent", "Account", "Model").
pub fn column_heading(label: impl Into<SharedString>, cx: &App) -> Div {
    div().px_2().pt_1p5().pb_1().text_size(ui_xs_size(cx)).text_color(cx.theme().muted_foreground).child(label.into())
}

/// The floating panel behind every menu and picker: white card, hairline border, soft shadow.
pub fn popover_surface(cx: &App) -> Div {
    let theme = cx.theme();
    let dark = theme.mode.is_dark();
    v_flex()
        .bg(theme.popover)
        .text_color(theme.popover_foreground)
        .border_1()
        .border_color(theme.border)
        .rounded(radius_lg())
        .overflow_hidden()
        .shadow(vec![
            BoxShadow { color: black().opacity(if dark { 0.3 } else { 0.04 }), offset: point(px(0.), px(1.)), blur_radius: px(2.), spread_radius: px(0.), inset: false },
            BoxShadow { color: black().opacity(if dark { 0.5 } else { 0.1 }), offset: point(px(0.), px(12.)), blur_radius: px(32.), spread_radius: px(0.), inset: false },
        ])
}

/// A message you sent: a square right-aligned block with a hairline edge, matching the thread view.
pub fn user_message(id: impl Into<SharedString>, text: &str, cx: &App) -> Div {
    let theme = cx.theme();
    let id = id.into();
    h_flex().w_full().justify_end().child(
        div()
            .max_w(relative(0.8))
            .px_3p5()
            .py_2p5()
            .bg(theme.secondary)
            .border_1()
            .border_color(hairline(theme))
            .text_color(theme.foreground)
            .child(TextView::markdown(id, text.to_string()).selectable(true).text_size(ui_size(cx))),
    )
}

/// An agent reply: plain text, with Copy and the time on a quiet row under it.
pub fn agent_message(id: impl Into<SharedString>, text: &str, time: Option<SharedString>, cx: &App) -> Div {
    let theme = cx.theme();
    let id: SharedString = id.into();
    let copied = text.to_string();
    let actions = h_flex()
        .gap_1()
        .items_center()
        .text_size(ui_xs_size(cx))
        .text_color(theme.muted_foreground)
        .child(
            Button::new(SharedString::from(format!("{id}-copy")))
                .ghost()
                .with_size(ACTION_BUTTON)
                .icon(crate::mirai_icon("copy").size(px(14.)))
                .tooltip("Copy")
                .on_click(move |_, _, cx| {
                    agent::sounds::play(agent::sounds::Sound::Copied);
                    cx.write_to_clipboard(ClipboardItem::new_string(copied.clone()))
                }),
        )
        .children(time.map(|time| div().pl_1().child(time)));
    v_flex()
        .w_full()
        .gap_1()
        .child(TextView::markdown(id, text.to_string()).selectable(true).text_size(ui_size(cx)))
        .child(actions)
}
