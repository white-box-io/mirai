//! The Browser pane's frame around the page: tab strip, toolbar, address suggestions, find bar and load bar.

mod address_field;
mod bookmark_menu;
mod bookmark_organiser;
mod bookmark_search;
mod bookmarks_dropdown;
mod downloads_menu;
mod prompt_bar;
mod site_permissions_menu;
mod tab_menu;
mod tab_strip;
mod toolbar;

use std::time::Duration;

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::Input;
use gpui_kit::component::{ActiveTheme as _, Sizable as _, h_flex, v_flex};
use gpui_kit::*;
use ui::kit::tokens;

use crate::MiraiWindow;
use crate::browser_overlay::overlay_probe;

pub(crate) use toolbar::TOOLBAR_HEIGHT;

const TAB_STRIP_HEIGHT: f32 = tab_strip::STRIP_HEIGHT;
const SUGGESTION_ROW_HEIGHT: f32 = 30.;
/// Lets a click on a suggestion land before the list closes when the address loses focus.
const CLOSE_DELAY: Duration = Duration::from_millis(180);

/// "3 of 12" once the engine counted matches, else the key hint.
fn find_hint(count: Option<(i32, i32)>) -> String {
    match count {
        Some((0, _)) => "No matches".to_string(),
        Some((total, active)) => format!("{active} of {total}  ·  Enter: next · Shift+Enter: previous"),
        None => "Enter: next · Shift+Enter: previous".to_string(),
    }
}

impl MiraiWindow {
    /// The address text changed: show matching bookmarks and history.
    pub(crate) fn on_address_typed(&mut self, id: u32, cx: &mut Context<Self>) {
        let Some(address) = self.browsers.get(&id).and_then(|browser| browser.address.clone()) else { return };
        let text = address.read(cx).value().to_string();
        self.browser_shared.suggestions = self.browser_shared.library.suggestions(&text);
        self.browser_shared.suggestion_index = 0;
        cx.notify();
    }

    pub(crate) fn close_address_suggestions_soon(&mut self, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(CLOSE_DELAY).await;
            let _ = this.update(cx, |this, cx| this.close_address_suggestions(cx));
        })
        .detach();
    }

    pub(crate) fn close_address_suggestions(&mut self, cx: &mut Context<Self>) {
        if !self.browser_shared.suggestions.is_empty() {
            self.browser_shared.suggestions.clear();
            cx.notify();
        }
    }

    fn render_address_suggestions(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if self.browser_shared.suggestions.is_empty() {
            return None;
        }
        let theme = cx.theme().clone();
        let rows: Vec<AnyElement> = self
            .browser_shared
            .suggestions
            .clone()
            .into_iter()
            .enumerate()
            .map(|(index, suggestion)| {
                let url = suggestion.url.clone();
                h_flex()
                    .id(("browser-suggestion", index))
                    .h(px(SUGGESTION_ROW_HEIGHT))
                    .px_2()
                    .gap_2()
                    .items_center()
                    .rounded(tokens::button_radius())
                    .cursor_pointer()
                    .hover(|row| row.bg(theme.secondary_hover))
                    .child(ui::mirai_icon(if suggestion.bookmarked { "star" } else { "clock" }).text_color(theme.muted_foreground))
                    .child(div().flex_none().max_w(px(260.)).truncate().text_sm().text_color(theme.foreground).child(if suggestion.title.is_empty() { suggestion.url.clone() } else { suggestion.title.clone() }))
                    .child(div().flex_1().min_w_0().truncate().text_xs().text_color(theme.muted_foreground).child(suggestion.url))
                    .on_mouse_down(MouseButton::Left, cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        this.close_address_suggestions(cx);
                        this.browser_navigate(url.clone(), cx);
                    }))
                    .into_any_element()
            })
            .collect();
        let list = v_flex()
            .absolute()
            .top(px(TAB_STRIP_HEIGHT + TOOLBAR_HEIGHT))
            .left(px(88.))
            .right(px(96.))
            .p_1()
            .gap_0p5()
            .bg(theme.popover)
            .border_1()
            .border_color(theme.border)
            .rounded(tokens::button_radius())
            .shadow_lg()
            .child(overlay_probe())
            .children(rows);
        Some(deferred(list).with_priority(1).into_any_element())
    }

    fn render_find_bar(&mut self, id: u32, cx: &mut Context<Self>) -> Option<AnyElement> {
        let find = self.browsers.get(&id)?.find.clone()?;
        Some(
            h_flex()
                .w_full()
                .flex_none()
                .px_2()
                .py_1()
                .gap_1()
                .items_center()
                .border_b_1()
                .border_color(ui::synara::inset_border(cx))
                .child(ui::mirai_icon("search").text_color(cx.theme().muted_foreground))
                .child(div().w(px(260.)).child(Input::new(&find)))
                .child(div().text_xs().text_color(cx.theme().muted_foreground).child(find_hint(self.browsers.get(&id)?.find_count)))
                .child(div().flex_1())
                .child(Button::new("browser-find-close").ghost().xsmall().icon(ui::mirai_icon("close").size(tokens::ICON)).tooltip("Close").on_click(cx.listener(move |this, _, _, cx| this.close_find_bar(id, cx))))
                .into_any_element(),
        )
    }

    /// A thin bar under the toolbar while the page loads.
    fn render_load_bar(&self, id: u32, cx: &App) -> AnyElement {
        let loading = self.browsers.get(&id).is_some_and(|browser| browser.loading);
        let bar = div().h(px(2.)).w_full().flex_none();
        if !loading {
            return bar.into_any_element();
        }
        let color = cx.theme().primary;
        bar.child(
            div().h_full().w(relative(0.3)).bg(color).with_animation(
                ("browser-load-bar", id),
                Animation::new(Duration::from_millis(1200)).repeat(),
                |bar, progress| bar.ml(relative(progress * 0.7)),
            ),
        )
        .into_any_element()
    }

    /// Tab strip, toolbar, load bar and find bar, with the suggestion list floating over the page.
    pub(crate) fn render_browser_chrome(&mut self, id: u32, window: &mut Window, cx: &mut Context<Self>) -> (Vec<AnyElement>, Option<AnyElement>) {
        let mut rows = vec![self.render_browser_tab_strip(id, cx), self.render_browser_toolbar(id, window, cx)];
        rows.push(self.render_load_bar(id, cx));
        rows.extend(self.render_prompt_bar(id, cx));
        rows.extend(self.render_http_status_notice(id, cx));
        rows.extend(self.render_find_bar(id, cx));
        (rows, self.render_address_suggestions(cx))
    }
}
