//! Debug console: console lines and the REPL input in a collapsible pane at the bottom of the view.

use gpui_kit::component::input::Input;
use gpui_kit::component::{ActiveTheme as _, h_flex, v_flex};
use gpui_kit::*;

use super::view::DebugViewState;
use crate::MiraiWindow;
use crate::drawer::meta_text;
use crate::settings_kit::CONTROL_HEIGHT;

const PANE_HEIGHT: Pixels = px(160.);

impl MiraiWindow {
    pub(super) fn render_debug_console(&self, state: &Entity<DebugViewState>, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let expanded = state.read(cx).console_expanded;
        let line_count = self.debugger.console.len();
        let scroll = state.read(cx).console_scroll.clone();
        let repl_input = state.read(cx).repl_input.clone();
        let toggle_view = state.clone();
        let palette = ::theme::palette(cx);
        let header = h_flex()
            .id("debug-console-toggle")
            .h(px(28.))
            .flex_none()
            .px(px(14.))
            .gap(px(6.))
            .items_center()
            .border_t_1()
            .border_color(palette.line)
            .cursor_pointer()
            .hover(move |style| style.bg(palette.hover))
            .child(ui::mirai_icon(if expanded { "chevron-down" } else { "chevron-right" }).text_color(palette.text_muted))
            .child(div().text_size(ui::kit::tokens::text_ui_sm(cx)).text_color(palette.text_muted).child("Debug console"))
            .child(meta_text(line_count.to_string(), cx))
            .on_click(cx.listener(move |_this, _, _, cx| {
                toggle_view.update(cx, |view, _| view.console_expanded = !view.console_expanded);
                cx.notify();
            }));
        // Up to the state's console cap: a uniform list lays out only the rows on screen.
        let body = expanded.then(|| {
            let mono = theme.mono_font_family.clone();
            v_flex()
                .w_full()
                .flex_none()
                .child(
                    div().h(PANE_HEIGHT).flex_none().overflow_hidden().px_3().py_1().font_family(mono).text_size(ui::kit::tokens::text_ui_sm(cx)).child(
                        uniform_list(
                            "debug-console-lines",
                            line_count,
                            cx.processor(|this, range: std::ops::Range<usize>, _, _| {
                                range
                                    .filter_map(|index| this.debugger.console.get(index).map(|line| div().h(px(16.)).whitespace_nowrap().child(line.clone())))
                                    .collect::<Vec<_>>()
                            }),
                        )
                        .track_scroll(&scroll)
                        .size_full(),
                    ),
                )
                .child(div().px(px(8.)).pb_1().child(Input::new(&repl_input).h(CONTROL_HEIGHT)))
        });
        v_flex().w_full().flex_none().child(header).children(body).into_any_element()
    }
}
