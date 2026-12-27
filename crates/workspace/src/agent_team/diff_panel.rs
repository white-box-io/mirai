//! The diff side panel beside the room: one file's +/− lines from the member that changed it, with Open and close.

use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::{ActiveTheme as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use agent::changes::DiffLineKind;
use ui::kit::team_pieces::team_tones;

use super::changes_row::plus_minus;
use super::icon;
use crate::MiraiWindow;

const PANEL_WIDTH: f32 = 420.;

impl MiraiWindow {
    pub(super) fn render_diff_panel(&self, thread_id: &str, path: &str, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let tones = team_tones(cx);
        let mono = theme.mono_font_family.clone();
        let (change, cwd) = {
            let hub = self.hub.read();
            let thread = hub.thread(thread_id);
            let change = thread.and_then(|thread| thread.changes.iter().find(|change| change.path == path).cloned());
            (change, thread.map(|thread| thread.cwd.clone()).unwrap_or_default())
        };
        let open_path = path.to_string();
        let head = h_flex()
            .h(px(36.))
            .flex_none()
            .px(px(12.))
            .gap(px(8.))
            .items_center()
            .border_b_1()
            .border_color(tones.line)
            .child(icon("file", 14., theme.muted_foreground))
            .child(
                div()
                    .id("team-diff-open")
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .font_family(mono.clone())
                    .text_size(ui::kit::scale::TypeStyle::Small.size(cx))
                    .cursor_pointer()
                    .hover(|style| style.underline())
                    .child(hub::relative_path(path, &cwd))
                    .on_click(cx.listener(move |this, event: &ClickEvent, window, cx| this.open_room_file(&open_path, event.modifiers().control, window, cx))),
            )
            .when_some(change.as_ref(), |row, change| row.child(plus_minus(change.added, change.removed, cx)))
            .child(
                div()
                    .id("team-diff-close")
                    .flex_none()
                    .cursor_pointer()
                    .child(icon("close", 14., theme.muted_foreground))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.team_ui.diff = None;
                        cx.notify();
                    })),
            );
        let mut lines = v_flex().w_full().py(px(6.)).font_family(mono).text_size(ui::kit::scale::TypeStyle::Small.size(cx));
        match &change {
            Some(change) => {
                for (kind, text) in &change.lines {
                    let (prefix, color, fill) = match kind {
                        DiffLineKind::Added => ("+", tones.ok, Some(tones.ok_soft)),
                        DiffLineKind::Removed => ("\u{2212}", tones.bad, Some(tones.bad_soft)),
                        DiffLineKind::Context => (" ", theme.muted_foreground, None),
                        DiffLineKind::Hunk => ("", tones.faint, None),
                    };
                    lines = lines.child(div().px(px(12.)).text_color(color).when_some(fill, |line, fill| line.bg(fill)).child(format!("{prefix} {text}")));
                }
            }
            None => lines = lines.child(div().px(px(12.)).text_color(theme.muted_foreground).child("No diff for this file yet.")),
        }
        v_flex()
            .w(px(PANEL_WIDTH))
            .flex_none()
            .h_full()
            .border_l_1()
            .border_color(tones.line)
            .bg(::theme::palette(cx).panel)
            .child(head)
            .child(div().id("team-diff-lines").flex_1().min_h_0().overflow_y_scrollbar().child(lines))
            .into_any_element()
    }
}
