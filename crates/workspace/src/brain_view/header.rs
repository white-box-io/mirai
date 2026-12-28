//! The Brain tab's header: the three view buttons, the folder crumbs, today's counts and the panel buttons.

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{Selectable as _, Sizable as _, h_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use ui::kit::shell::icon_button::{icon_button, small_icon_button};

use super::{BrainView, Mode, plural, thousands};

impl BrainView {
    pub(super) fn render_header(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let palette = ::theme::palette(cx);
        let mut modes = h_flex().flex_none().gap_0p5().items_center();
        for (id, label, target) in [("brain-mode-atlas", "Atlas", Mode::Atlas), ("brain-mode-live", "Live", Mode::Live), ("brain-mode-graph", "Graph", Mode::Graph)] {
            modes = modes.child(Button::new(id).ghost().small().label(label).selected(self.mode == target).on_click(cx.listener(move |this, _, _, cx| this.set_mode(target, cx))));
        }
        let place = if self.mode == Mode::Live { div().flex_1().into_any_element() } else { self.render_crumbs(cx).into_any_element() };
        let (mut lines, mut reads, mut rereads, mut edits) = (0u64, 0u32, 0u32, 0u32);
        for file in &self.files {
            lines += file.lines as u64;
            reads += file.reads;
            rereads += file.rereads;
            edits += file.edits;
        }
        // Short in the bar; the full counts show on hover.
        let stats = format!("{} \u{b7} {} edits today", plural(self.files.len(), "file"), edits);
        let stats_detail = format!("{} lines \u{b7} today {} reads, {} re-reads, {} edits", thousands(lines), reads, rereads, edits);
        h_flex()
            .flex_none()
            .h(::theme::sizes::PANEL_HEADER_HEIGHT)
            .pl_3()
            .pr(px(6.))
            .gap_3()
            .items_center()
            .border_b_1()
            .border_color(palette.line)
            .child(ui::mirai_icon("brain").text_color(palette.text_muted))
            .child(modes)
            .child(div().flex_none().w(px(1.)).h(px(14.)).bg(palette.line_strong))
            .child(place)
            .child(div().id("brain-stats").flex_none().truncate().text_size(ui::kit::tokens::text_ui_sm(cx)).text_color(palette.text_muted).child(stats).tooltip(move |window, cx| gpui_kit::component::tooltip::Tooltip::new(stats_detail.clone()).build(window, cx)))
            .when(self.loading, |bar| bar.child(ui::spinner(palette.text_muted)))
            .when(self.mode != Mode::Live, |bar| {
                let icon = if self.side_open { "layout-right-on" } else { "layout-right" };
                bar.child(
                    icon_button("brain-side-toggle", icon, self.side_open, cx)
                        .tooltip(if self.side_open { "Hide the side panel" } else { "Show the side panel" })
                        .on_click(cx.listener(|this, _, _, cx| this.toggle_side(cx))),
                )
            })
            .child(small_icon_button("brain-refresh", "refresh", cx).tooltip("Read the brain again").on_click(cx.listener(|this, _, _, cx| this.refresh(cx))))
    }

    fn render_crumbs(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let muted = ::theme::palette(cx).text_muted;
        let mut crumbs = h_flex().flex_1().min_w_0().gap_0p5().items_center().overflow_hidden();
        let project_name = self.project.as_ref().and_then(|project| project.file_name()).map_or("Project".to_string(), |name| name.to_string_lossy().into_owned());
        crumbs = crumbs.child(crumb("brain-crumb-top".into(), project_name, String::new(), self.folder.is_empty(), cx));
        let mut prefix = String::new();
        let parts: Vec<&str> = self.folder.trim_end_matches('/').split('/').filter(|part| !part.is_empty()).collect();
        for (index, part) in parts.iter().enumerate() {
            prefix.push_str(part);
            prefix.push('/');
            let last = index + 1 == parts.len();
            crumbs = crumbs.child(div().flex_none().text_size(ui::kit::tokens::text_ui_sm(cx)).text_color(muted).child("/")).child(crumb(("brain-crumb", index).into(), part.to_string(), prefix.clone(), last, cx));
        }
        crumbs
    }
}

fn crumb(id: ElementId, label: String, prefix: String, current: bool, cx: &mut Context<BrainView>) -> impl IntoElement + use<> {
    let palette = ::theme::palette(cx);
    div()
        .id(id)
        .flex_none()
        .max_w(px(180.))
        .truncate()
        .px_1()
        .rounded(ui::kit::tokens::radius_md())
        .text_size(ui::kit::tokens::text_ui_sm(cx))
        .when(current, |crumb| crumb.font_weight(FontWeight::MEDIUM).text_color(palette.text))
        .when(!current, |crumb| crumb.text_color(palette.text_muted).cursor_pointer().hover(move |style| style.bg(palette.hover)))
        .child(label)
        .when(!current, |crumb| crumb.on_click(cx.listener(move |this, _, _, cx| this.open_folder(prefix.clone(), cx))))
}
