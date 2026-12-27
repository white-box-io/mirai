//! "Preview to the side": the rendered markdown beside the text editor, refreshed shortly after each edit.

use gpui_kit::component::ActiveTheme as _;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use std::time::Duration;

use crate::split_view::{is_narrow, width_probe};
use crate::{EditorPane, markdown_view};

const REFRESH_DELAY: Duration = Duration::from_millis(300);

#[derive(Default)]
pub struct SidePreview {
    on: bool,
    text: SharedString,
    task: Option<Task<()>>,
}

impl EditorPane {
    pub fn side_preview_on(&self) -> bool {
        self.side_preview.on
    }

    /// True when the shown tab is a markdown file in text mode.
    pub fn can_side_preview(&self) -> bool {
        self.files.get(self.active).is_some_and(|file| markdown_view::is_markdown(&file.path) && !file.markdown_view && !file.read_only)
    }

    pub fn toggle_side_preview(&mut self, cx: &mut Context<Self>) {
        self.side_preview.on = !self.side_preview.on && self.can_side_preview();
        self.refresh_side_text(cx);
    }

    fn refresh_side_text(&mut self, cx: &mut Context<Self>) {
        if self.side_preview.on {
            self.side_preview.text = self.files.get(self.active).map(|file| SharedString::from(file.editor.read(cx).value().to_string())).unwrap_or_default();
        }
        cx.notify();
    }

    pub(crate) fn schedule_side_preview(&mut self, editor_id: EntityId, cx: &mut Context<Self>) {
        let is_active = self.files.get(self.active).is_some_and(|file| file.editor.entity_id() == editor_id);
        if !self.side_preview.on || !is_active {
            return;
        }
        self.side_preview.task = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(REFRESH_DELAY).await;
            this.update(cx, |pane, cx| pane.refresh_side_text(cx)).ok();
        }));
    }

    /// `body` with the rendered markdown on its right (below it in a narrow pane).
    pub(crate) fn with_side_preview(&self, body: AnyElement, cx: &mut Context<Self>) -> AnyElement {
        let Some(_) = self.files.get(self.active).filter(|file| self.side_preview.on && markdown_view::is_markdown(&file.path) && !file.markdown_view) else { return body };
        let narrow = is_narrow();
        let preview = self.render_markdown_view("markdown-side-view", &self.side_preview.text);
        let border = ::theme::palette(cx).line;
        let pane = div().flex().flex_1().min_w_0().min_h_0().border_color(border).bg(cx.theme().background).child(preview);
        div()
            .relative()
            .flex()
            .flex_1()
            .min_h_0()
            .w_full()
            .min_w_0()
            .when(narrow, |container| container.flex_col())
            .child(width_probe())
            .child(div().flex().flex_1().min_w_0().min_h_0().child(body))
            .child(if narrow { pane.border_t_1() } else { pane.border_l_1() })
            .into_any_element()
    }
}
