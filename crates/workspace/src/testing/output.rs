//! Test output: the last run's output lines, capped, in a collapsible pane at the bottom of the view.

use std::collections::VecDeque;

use gpui_kit::component::{ActiveTheme as _, h_flex, v_flex};
use gpui_kit::*;

use crate::MiraiWindow;
use crate::drawer::meta_text;

pub(crate) const MAX_OUTPUT_LINES: usize = 5_000;
const PANE_HEIGHT: Pixels = px(160.);

#[derive(Default)]
pub(crate) struct OutputLog {
    lines: VecDeque<String>,
    pub(crate) expanded: bool,
}

impl OutputLog {
    pub(crate) fn clear(&mut self) {
        self.lines.clear();
    }

    pub(crate) fn len(&self) -> usize {
        self.lines.len()
    }

    pub(crate) fn push_line(&mut self, line: &str) {
        if self.lines.len() >= MAX_OUTPUT_LINES {
            self.lines.pop_front();
        }
        self.lines.push_back(line.to_string());
    }

    fn line(&self, index: usize) -> Option<&str> {
        self.lines.get(index).map(String::as_str)
    }
}

impl MiraiWindow {
    pub(crate) fn toggle_testing_output(&mut self, cx: &mut Context<Self>) {
        self.testing.output.expanded = !self.testing.output.expanded;
        cx.notify();
    }

    pub(crate) fn render_testing_output(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let output = &self.testing.output;
        let expanded = output.expanded;
        let palette = ::theme::palette(cx);
        let header = h_flex()
            .id("testing-output-toggle")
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
            .child(div().text_size(ui::kit::tokens::text_ui_sm(cx)).text_color(palette.text_muted).child("Output"))
            .child(meta_text(output.len().to_string(), cx))
            .on_click(cx.listener(|this, _, _, cx| this.toggle_testing_output(cx)));
        // Up to MAX_OUTPUT_LINES lines: a uniform list lays out only the rows on screen.
        let body = expanded.then(|| {
            let mono = theme.mono_font_family.clone();
            div().h(PANE_HEIGHT).flex_none().overflow_hidden().px_3().py_1().font_family(mono).text_size(ui::kit::tokens::text_ui_sm(cx)).child(
                uniform_list(
                    "testing-output-lines",
                    output.len(),
                    cx.processor(|this, range: std::ops::Range<usize>, _, _| {
                        range
                            .filter_map(|index| this.testing.output.line(index).map(|line| div().h(px(16.)).whitespace_nowrap().child(line.to_string())))
                            .collect::<Vec<_>>()
                    }),
                )
                .track_scroll(&self.testing.output_scroll)
                .size_full(),
            )
        });
        v_flex().w_full().flex_none().child(header).children(body).into_any_element()
    }
}
