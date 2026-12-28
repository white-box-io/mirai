//! The address bar: a pill with a lock for https. Typing shows the input with a blue border; otherwise
//! the host in bright text and the rest of the address dimmed.

use gpui_kit::component::input::{Input, InputState};
use gpui_kit::component::{ActiveTheme as _, h_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use ui::kit::tokens;

use crate::MiraiWindow;

const FIELD_HEIGHT: Pixels = px(32.);

/// Splits `https://github.com/a/b` into ("github.com", "/a/b"); the scheme is dropped.
fn split_address(text: &str) -> (&str, &str) {
    let without_scheme = text.split_once("://").map_or(text, |(_, rest)| rest);
    match without_scheme.find(['/', '?', '#']) {
        Some(end) => without_scheme.split_at(end),
        None => (without_scheme, ""),
    }
}

fn select_all_in(input: &Entity<InputState>, window: &mut Window, cx: &mut App) {
    input.read(cx).focus_handle(cx).focus(window, cx);
    window.defer(cx, |window, cx| window.dispatch_action(Box::new(gpui_kit::component::input::SelectAll), cx));
}

impl MiraiWindow {
    pub(super) fn render_address_field(&mut self, id: u32, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let Some(address) = self.browsers.get(&id).and_then(|browser| browser.address.clone()) else { return div().flex_1().into_any_element() };
        let theme = cx.theme().clone();
        let focused = address.read(cx).focus_handle(cx).is_focused(window);
        let text = address.read(cx).value().to_string();
        let secure = text.starts_with("https://");
        let body = if focused { self.render_address_input(&address) } else { self.render_address_display(&address, &text, cx) };
        h_flex()
            .flex_1()
            .min_w_0()
            .h(FIELD_HEIGHT)
            .px_3()
            .gap_2()
            .items_center()
            .rounded_full()
            .bg(tokens::field_fill(cx))
            .border_1()
            .border_color(if focused { theme.primary } else { tokens::border_light(cx) })
            .when(secure, |field| field.child(ui::mirai_icon("lock").size(px(14.)).text_color(theme.muted_foreground)))
            .child(body)
            .into_any_element()
    }

    fn render_address_input(&self, address: &Entity<InputState>) -> AnyElement {
        div().flex_1().min_w_0().child(Input::new(address).appearance(false).bordered(false).focus_bordered(false)).into_any_element()
    }

    fn render_address_display(&self, address: &Entity<InputState>, text: &str, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let address = address.clone();
        let (host, rest) = split_address(text);
        let label = h_flex().min_w_0().overflow_hidden().text_size(ui::kit::tokens::text_ui(cx)).whitespace_nowrap();
        let label = if text.is_empty() {
            label.text_color(tokens::placeholder(cx)).child("Search or type a url")
        } else {
            label.child(div().text_color(theme.foreground).child(host.to_string())).child(div().text_color(theme.muted_foreground).child(rest.to_string()))
        };
        div()
            .id("browser-address-display")
            .flex_1()
            .min_w_0()
            .cursor_text()
            .child(label)
            .on_click(move |_, window, cx| select_all_in(&address, window, cx))
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::split_address;

    #[::core::prelude::v1::test]
    fn host_and_rest_are_split() {
        assert_eq!(split_address("https://github.com/a/b?x=1"), ("github.com", "/a/b?x=1"));
        assert_eq!(split_address("http://localhost:3000"), ("localhost:3000", ""));
        assert_eq!(split_address("about:blank"), ("about:blank", ""));
    }
}
