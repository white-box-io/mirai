//! Drawing the Browser pane: its frame (see `chrome/`), error list, and the area the native WebView2 sits on.

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{ActiveTheme as _, Disableable as _, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use ui::kit::tokens;

use crate::MiraiWindow;
use crate::browser_engine::Area;
use crate::browser_overlay::OverlayPhase;
use crate::browser_urls::short_host;

const ERROR_LIST_HEIGHT: Pixels = px(132.);

impl MiraiWindow {
    pub(crate) fn render_browser_pane(&mut self, id: u32, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        self.ensure_browser_started(id, window, cx);
        if self.dock.shows(crate::dock_tabs::DockPane::Browser) {
            self.ensure_browser_engine(id, window, cx);
        }
        let Some(errors_open) = self.browsers.get(&id).map(|browser| browser.errors_open) else { return div().size_full().into_any_element() };
        let (chrome_rows, suggestions) = self.render_browser_chrome(id, window, cx);
        let errors = errors_open.then(|| self.render_browser_errors(id, cx));
        let server_notice = self.render_server_notice(cx);
        v_flex()
            .relative()
            .size_full()
            .min_w_0()
            .id(("browser-pane", id))
            .capture_any_mouse_down(cx.listener(move |this, _, _, cx| this.prewarm_browser_snapshot(id, cx)))
            .children(chrome_rows)
            .children(server_notice)
            .children(errors)
            .child(self.render_browser_surface(id, cx))
            .children(suggestions)
            .into_any_element()
    }

    fn render_browser_errors(&mut self, id: u32, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let error_rows = self.browsers.get(&id).map(|browser| browser.errors.iter().rev().map(|error| (error.source.clone(), error.text.clone())).collect::<Vec<_>>()).unwrap_or_default();
        let error_total = error_rows.len();
        let rows: Vec<AnyElement> = error_rows
            .into_iter()
            .map(|(source, text)| {
                h_flex()
                    .w_full()
                    .gap_1()
                    .items_start()
                    .child(div().flex_none().text_size(ui::kit::tokens::text_ui_sm(cx)).text_color(theme.muted_foreground).child(source))
                    .child(div().flex_1().min_w_0().text_size(ui::kit::tokens::text_ui_sm(cx)).text_color(theme.foreground).child(text))
                    .into_any_element()
            })
            .collect();
        let empty = rows.is_empty();
        v_flex()
            .w_full()
            .flex_none()
            .border_b_1()
            .border_color(ui::synara::inset_border(cx))
            .child(
                h_flex()
                    .w_full()
                    .px_2()
                    .py_0p5()
                    .gap_1()
                    .items_center()
                    .child(div().flex_1().min_w_0().truncate().text_size(ui::kit::tokens::text_ui_sm(cx)).text_color(theme.muted_foreground).child(format!("{error_total} on this page")))
                    .child(Button::new("browser-errors-clear").ghost().label("Clear").on_click(cx.listener(move |this, _, _, cx| {
                        if let Some(browser) = this.browsers.get_mut(&id) {
                            browser.errors.clear();
                        }
                        cx.notify();
                    })))
                    .child(Button::new("browser-errors-send").primary().label("Send to chat").disabled(empty).on_click(cx.listener(move |this, _, window, cx| this.browser_send_errors_to_chat(id, window, cx)))),
            )
            .child(
                div()
                    .id("browser-error-rows")
                    .max_h(ERROR_LIST_HEIGHT)
                    .overflow_y_scroll()
                    .px_2()
                    .pb_1()
                    .child(v_flex().gap_0p5().children(rows)),
            )
            .into_any_element()
    }

    /// "localhost:5173 is running. Open in browser", shown in the Browser pane and over the terminal.
    pub(crate) fn render_server_notice(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let url = self.browser_shared.server_url.clone()?;
        let theme = cx.theme().clone();
        let open_url = url.clone();
        Some(
            h_flex()
                .w_full()
                .flex_none()
                .min_w_0()
                .px_2()
                .py_1()
                .gap_1()
                .items_center()
                .bg(ui::kit::tokens::sidebar_selected(cx))
                .child(div().flex_1().min_w_0().truncate().text_size(ui::kit::tokens::text_ui_sm(cx)).text_color(theme.foreground).child(format!("{} is running", short_host(&url))))
                .child(Button::new("browser-server-open").primary().label("Open in browser").on_click(cx.listener(move |this, _, _, cx| {
                    this.browser_navigate(open_url.clone(), cx);
                })))
                .child(Button::new("browser-server-dismiss").xsmall().ghost().icon(ui::mirai_icon("close").size(tokens::ICON)).tooltip("Dismiss").on_click(cx.listener(|this, _, _, cx| this.browser_dismiss_server(cx))))
                .into_any_element(),
        )
    }

    /// The area under the toolbar. A canvas measures it; the native window follows those bounds.
    fn render_browser_surface(&mut self, id: u32, cx: &mut Context<Self>) -> AnyElement {
        let background = cx.theme().muted;
        let Some(browser) = self.browsers.get(&id) else { return div().flex_1().into_any_element() };
        if let Some(message) = &browser.start_error {
            return div().flex_1().min_h_0().p_4().bg(background).text_size(ui::kit::tokens::text_ui(cx)).text_color(cx.theme().danger).child(message.clone()).into_any_element();
        }
        let load_error = browser.load_error.clone();
        let engine = browser.engine.clone();
        let device_width = browser.device.width();
        let may_show = self.browser_may_show(id) && browser.overlay != OverlayPhase::Hidden && load_error.is_none();
        let stand_in = self.render_browser_stand_in(id, device_width, cx);
        let probe = canvas(
            move |bounds, _, _| {
                let width = f32::from(bounds.size.width);
                if let Some(engine) = &engine {
                    let page_width = device_width.map_or(width, |wanted| wanted.min(width));
                    let area = Area { x: f32::from(bounds.origin.x) + (width - page_width) / 2., y: f32::from(bounds.origin.y), width: page_width, height: f32::from(bounds.size.height) };
                    engine.set_area(area);
                    engine.set_visible(may_show);
                }
            },
            |_, _, _, _| {},
        )
        .absolute()
        .size_full();
        let error_page = load_error.map(|(url, reason)| self.render_load_error(id, url, reason, cx));
        div().relative().flex_1().min_h_0().w_full().bg(background).overflow_hidden().child(probe).children(stand_in).children(error_page).into_any_element()
    }

    /// Shown instead of the page when a load failed, timed out or crashed twice.
    fn render_load_error(&mut self, id: u32, url: String, reason: String, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        v_flex()
            .absolute()
            .size_full()
            .items_center()
            .justify_center()
            .gap_2()
            .p_6()
            .bg(theme.background)
            .child(div().text_size(ui::kit::tokens::text_ui_lg(cx)).font_weight(FontWeight::MEDIUM).text_color(theme.foreground).child("Can't open this page"))
            .child(div().max_w(px(420.)).text_size(ui::kit::tokens::text_ui(cx)).text_center().text_color(theme.muted_foreground).child(reason))
            .when(!url.is_empty(), |page| page.child(div().max_w(px(420.)).truncate().text_size(ui::kit::tokens::text_ui_sm(cx)).text_color(theme.muted_foreground).child(url)))
            .child(
                h_flex()
                    .gap_2()
                    .child(Button::new("browser-go-back").label("Go back").on_click(cx.listener(move |this, _, _, cx| this.browser_leave_error(id, cx))))
                    .child(Button::new("browser-retry").primary().label("Retry").on_click(cx.listener(move |this, _, _, cx| this.browser_retry(id, cx)))),
            )
            .into_any_element()
    }
}
