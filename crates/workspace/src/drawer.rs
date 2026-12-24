//! A right drawer laid over the whole window: scrim, resizable panel, header, body and an optional footer.
//! Generic shell: callers pass a title, a subtitle and views for the body, footer and header extras.

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{ActiveTheme as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::MiraiWindow;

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
        let theme = cx.theme().clone();
        let hairline = ui::synara::inset_border(cx);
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
            .bg(theme.background)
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
                .child(scrim)
                .child(panel)
                .into_any_element(),
        )
    }

    fn render_drawer_header(&self, drawer: &Drawer, hairline: Hsla, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let muted = cx.theme().muted_foreground;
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
                header.child(Button::new("drawer-back").ghost().label("\u{2039} Back").on_click(cx.listener(|this, _, _, cx| this.close_drawer(cx))))
            })
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .child(div().truncate().text_size(ui::kit::scale::TypeStyle::Title.size(cx)).font_weight(FontWeight::SEMIBOLD).child(drawer.title.clone()))
                    .child(div().truncate().text_size(ui::kit::scale::TypeStyle::Small.size(cx)).text_color(muted).child(drawer.subtitle.clone())),
            )
            .children(drawer.header_extras.clone())
            .child(Button::new("drawer-expand").ghost().icon(ui::mirai_icon("expand").text_color(muted)).tooltip(expand_tooltip).on_click(cx.listener(|this, _, _, cx| this.toggle_drawer_expanded(cx))))
            .child(Button::new("drawer-close").ghost().icon(ui::mirai_icon("close").text_color(muted)).tooltip("Close (Esc)").on_click(cx.listener(|this, _, _, cx| this.close_drawer(cx))))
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
