//! A right drawer laid over the whole window: scrim, resizable panel, header, body and an optional footer.
//! Generic shell: callers pass a title, a subtitle and views for the body, footer and header extras.

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use ui::kit::shell::icon_button::{icon_button, small_icon_button};
use ui::kit::tokens;

use crate::MiraiWindow;
use crate::settings_kit::CONTROL_HEIGHT;

const SIDE_HEADER_HEIGHT: Pixels = px(38.);
const LIST_ROW_HEIGHT: Pixels = px(28.);

/// The header row of a side view: its name, then the caller's 16 px icon buttons as more children.
pub(crate) fn side_header(title: impl Into<SharedString>, cx: &App) -> Div {
    let palette = ::theme::palette(cx);
    h_flex()
        .h(SIDE_HEADER_HEIGHT)
        .flex_none()
        .pl(px(14.))
        .pr(px(6.))
        .gap(px(2.))
        .items_center()
        .child(div().flex_1().min_w_0().truncate().text_size(tokens::text_ui(cx)).font_weight(FontWeight::MEDIUM).text_color(palette.text).child(title.into()))
}

/// The empty and error states: an icon, one line and, when there is something to do, its button.
pub(crate) fn state_note(icon: &'static str, line: impl Into<SharedString>, action: Option<AnyElement>, cx: &App) -> Div {
    let palette = ::theme::palette(cx);
    note_column()
        .child(ui::mirai_icon(icon).text_color(palette.text_muted))
        .child(div().text_center().text_size(tokens::text_ui(cx)).text_color(palette.text_soft).child(line.into()))
        .children(action)
}

pub(crate) fn loading_note(line: impl Into<SharedString>, cx: &App) -> Div {
    let palette = ::theme::palette(cx);
    note_column()
        .child(ui::spinner(palette.text_muted))
        .child(div().text_center().text_size(tokens::text_ui(cx)).text_color(palette.text_muted).child(line.into()))
}

fn note_column() -> Div {
    v_flex().w_full().flex_1().items_center().justify_center().gap(px(8.)).px(px(24.)).py(px(24.))
}

/// A 12 px muted label above a group of rows.
pub(crate) fn group_label(text: impl Into<SharedString>, cx: &App) -> Div {
    h_flex().h(LIST_ROW_HEIGHT).flex_none().px(px(8.)).gap(px(6.)).items_center().text_size(tokens::text_ui_sm(cx)).text_color(::theme::palette(cx).text_muted).child(text.into())
}

/// A count or other metadata: plain mono, muted.
pub(crate) fn meta_text(text: impl Into<SharedString>, cx: &App) -> Div {
    div().flex_none().font_family(::theme::CODE_FONT).text_size(tokens::text_ui_sm(cx)).text_color(::theme::palette(cx).text_muted).child(text.into())
}

/// A clickable list row: hover fill, or the selected fill with ink and weight. Trees set their own height.
pub(crate) fn list_row(id: impl Into<ElementId>, selected: bool, cx: &App) -> Stateful<Div> {
    let palette = ::theme::palette(cx);
    h_flex()
        .id(id)
        .h(LIST_ROW_HEIGHT)
        .w_full()
        .flex_none()
        .px(px(8.))
        .gap(px(8.))
        .items_center()
        .rounded(tokens::radius_md())
        .cursor_pointer()
        .text_size(tokens::text_ui(cx))
        .when(selected, |row| row.bg(palette.active).text_color(palette.text).font_weight(FontWeight::MEDIUM))
        .when(!selected, |row| row.text_color(palette.text_soft).hover(move |style| style.bg(palette.hover)))
}

/// A raised block with a hairline, for drawers and full pages.
pub(crate) fn card(cx: &App) -> Div {
    let palette = ::theme::palette(cx);
    v_flex().rounded(tokens::radius_2xl()).border_1().border_color(palette.line).bg(palette.raised)
}

actions!(drawer, [CloseDrawer]);

const KEY_CONTEXT: &str = "Drawer";
const DEFAULT_WIDTH: Pixels = px(760.);
const MIN_WIDTH: Pixels = px(480.);
const WINDOW_MARGIN: Pixels = px(120.);
const HEADER_HEIGHT: Pixels = px(52.);
const FOOTER_HEIGHT: Pixels = px(56.);
const RESIZE_HANDLE_WIDTH: Pixels = px(6.);
const SCRIM_OPACITY: f32 = 0.18;

pub(crate) fn bind_keys(cx: &mut App) {
    cx.bind_keys(default_bindings());
}

pub(crate) fn default_bindings() -> Vec<KeyBinding> {
    vec![KeyBinding::new("escape", CloseDrawer, Some(KEY_CONTEXT))]
}

pub(crate) struct Drawer {
    title: String,
    subtitle: String,
    header_extras: Option<AnyView>,
    body: AnyView,
    footer: Option<AnyView>,
    width: Pixels,
    expanded: bool,
    resizing: bool,
    focus_handle: FocusHandle,
}

impl Drawer {
    pub(crate) fn new(title: String, subtitle: String, body: AnyView, cx: &mut App) -> Self {
        Self { title, subtitle, header_extras: None, body, footer: None, width: DEFAULT_WIDTH, expanded: false, resizing: false, focus_handle: cx.focus_handle() }
    }

    /// Shown between the title and the expand button (a status chip, for example).
    #[allow(dead_code)]
    pub(crate) fn header_extras(mut self, extras: AnyView) -> Self {
        self.header_extras = Some(extras);
        self
    }

    pub(crate) fn footer(mut self, footer: AnyView) -> Self {
        self.footer = Some(footer);
        self
    }

    fn panel_width(&self, window: &Window) -> Pixels {
        let window_width = window.viewport_size().width;
        if self.expanded {
            return window_width;
        }
        self.width.min(window_width - WINDOW_MARGIN).max(MIN_WIDTH)
    }
}

impl MiraiWindow {
    pub(crate) fn open_drawer(&mut self, drawer: Drawer, window: &mut Window, cx: &mut Context<Self>) {
        let focus_handle = drawer.focus_handle.clone();
        if let Some(open_drawer) = self.drawer.take() {
            self.drawer_stack.push(open_drawer);
        }
        self.drawer = Some(drawer);
        window.focus(&focus_handle, cx);
        cx.notify();
    }

    /// Closes the open drawer; the one it covered, if any, comes back.
    pub(crate) fn close_drawer(&mut self, cx: &mut Context<Self>) {
        self.drawer = self.drawer_stack.pop();
        cx.notify();
    }

    fn toggle_drawer_expanded(&mut self, cx: &mut Context<Self>) {
        if let Some(drawer) = self.drawer.as_mut() {
            drawer.expanded = !drawer.expanded;
        }
        cx.notify();
    }

    fn start_drawer_resize(&mut self, cx: &mut Context<Self>) {
        if let Some(drawer) = self.drawer.as_mut() {
            drawer.resizing = true;
        }
        cx.notify();
    }

    fn resize_drawer(&mut self, mouse_x: Pixels, window: &Window, cx: &mut Context<Self>) {
        let Some(drawer) = self.drawer.as_mut().filter(|drawer| drawer.resizing) else { return };
        let window_width = window.viewport_size().width;
        drawer.width = (window_width - mouse_x).min(window_width - WINDOW_MARGIN).max(MIN_WIDTH);
        drawer.expanded = false;
        cx.notify();
    }

    fn stop_drawer_resize(&mut self) {
        if let Some(drawer) = self.drawer.as_mut() {
            drawer.resizing = false;
        }
    }

    /// The overlay for the open drawer, or None when closed.
    pub(crate) fn render_drawer(&self, window: &Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let drawer = self.drawer.as_ref()?;
        let palette = ::theme::palette(cx);
        let hairline = palette.line;
        let panel = v_flex()
            .id("drawer-panel")
            .key_context(KEY_CONTEXT)
            .track_focus(&drawer.focus_handle)
            .on_action(cx.listener(|this, _: &CloseDrawer, _, cx| this.close_drawer(cx)))
            .occlude()
            .absolute()
            .top_0()
            .right_0()
            .bottom_0()
            .w(drawer.panel_width(window))
            .bg(palette.panel)
            .border_l_1()
            .border_color(hairline)
            .shadow_lg()
            .child(self.render_drawer_header(drawer, hairline, cx))
            .child(div().flex_1().min_h_0().child(drawer.body.clone()))
            .children(drawer.footer.as_ref().map(|footer| div().h(FOOTER_HEIGHT).flex_none().border_t_1().border_color(hairline).child(footer.clone())))
            .child(self.render_resize_handle(cx));
        let scrim = div().id("drawer-scrim").absolute().inset_0().bg(gpui::black().opacity(SCRIM_OPACITY)).on_mouse_down(MouseButton::Left, cx.listener(|this, _, _, cx| this.close_drawer(cx)));
        Some(
            div()
                .id("drawer-overlay")
                .absolute()
                .inset_0()
                .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, window, cx| this.resize_drawer(event.position.x, window, cx)))
                .on_mouse_up(MouseButton::Left, cx.listener(|this, _, _, _| this.stop_drawer_resize()))
                .child(ui::motion::fade_in(scrim, "drawer-scrim-enter", ui::motion::POP_ENTER))
                .child(ui::motion::slide_in_right(panel, "drawer-panel-enter", 24.))
                // The browser page steps aside while the drawer and its scrim cover it.
                .child(crate::browser_overlay::overlay_probe())
                .into_any_element(),
        )
    }

    fn render_drawer_header(&self, drawer: &Drawer, hairline: Hsla, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let palette = ::theme::palette(cx);
        let expand_tooltip = if drawer.expanded { "Restore width" } else { "Full width" };
        h_flex()
            .h(HEADER_HEIGHT)
            .flex_none()
            .px_4()
            .gap_2()
            .items_center()
            .border_b_1()
            .border_color(hairline)
            .when(!self.drawer_stack.is_empty(), |header| {
                header.child(Button::new("drawer-back").ghost().h(CONTROL_HEIGHT).label("\u{2039} Back").on_click(cx.listener(|this, _, _, cx| this.close_drawer(cx))))
            })
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .child(div().truncate().text_size(tokens::text_ui_lg(cx)).font_weight(FontWeight::MEDIUM).text_color(palette.text).child(drawer.title.clone()))
                    .child(div().truncate().text_size(tokens::text_ui_sm(cx)).text_color(palette.text_muted).child(drawer.subtitle.clone())),
            )
            .children(drawer.header_extras.clone())
            .child(icon_button("drawer-expand", "expand", drawer.expanded, cx).tooltip(expand_tooltip).on_click(cx.listener(|this, _, _, cx| this.toggle_drawer_expanded(cx))))
            .child(small_icon_button("drawer-close", "close", cx).tooltip("Close (Esc)").on_click(cx.listener(|this, _, _, cx| this.close_drawer(cx))))
    }

    fn render_resize_handle(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        div()
            .id("drawer-resize-handle")
            .absolute()
            .top_0()
            .bottom_0()
            .left(-(RESIZE_HANDLE_WIDTH / 2.))
            .w(RESIZE_HANDLE_WIDTH)
            .cursor_col_resize()
            .on_mouse_down(MouseButton::Left, cx.listener(|this, _, _, cx| this.start_drawer_resize(cx)))    }
}
