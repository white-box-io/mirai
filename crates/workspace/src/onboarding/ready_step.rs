//! Step 5: a receipt of what was set up, the ring lit for every connected agent, and the first project.

use gpui_kit::component::{ActiveTheme as _, h_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::detect::summarize;
use super::screen::{ButtonSpec, Screen};
use super::tokens::stage_card;
use super::Action;
use crate::MiraiWindow;

struct ReceiptRow {
    label: &'static str,
    value: String,
    done: bool,
}

impl MiraiWindow {
    pub(super) fn ready_screen(&self, window: &Window, cx: &App) -> Screen {
        let mut screen = Screen::new("You're all set.", "Open a project to start", "Point Mirai at a folder on this computer.");
        screen.inline_actions = true;
        screen.primary = Some(ButtonSpec::primary("Open a project", Action::OpenProject));
        screen.secondary = Some(ButtonSpec::outline("Explore first", Action::Skip));
        screen.extras = vec![ButtonSpec::ghost("Back", Action::Back)];
        screen.aside = Some(self.receipt(cx));
        screen.stage_clips = true;
        screen.stage = Some(self.ring_stage(window, cx, false));
        screen
    }

    fn receipt_rows(&self) -> Vec<ReceiptRow> {
        let summary = summarize(self.onboarding.agents.as_deref().unwrap_or(&[]));
        let mut parts = vec![if summary.connected > 0 { format!("{} ready", summary.connected) } else { "None yet".to_string() }];
        if summary.needs_sign_in > 0 {
            parts.push(format!("{} {} sign-in", summary.needs_sign_in, if summary.needs_sign_in == 1 { "needs" } else { "need" }));
        }
        vec![ReceiptRow { label: "Agents", value: parts.join(" \u{00B7} "), done: summary.connected > 0 }]
    }

    fn receipt(&self, cx: &App) -> AnyElement {
        let theme = cx.theme();
        let rows = self.receipt_rows();
        let last = rows.len().saturating_sub(1);
        let size = ui::synara::ui_size(cx);
        let lines = rows.into_iter().enumerate().map(|(index, row)| {
            let mark = if row.done {
                ui::mirai_icon("check").size(px(14.)).text_color(theme.success).into_any_element()
            } else {
                div().w(px(10.)).h(px(1.5)).bg(theme.muted_foreground.opacity(0.6)).into_any_element()
            };
            h_flex()
                .h(px(40.))
                .items_center()
                .gap(px(12.))
                .px(px(16.))
                .text_size(size)
                .when(index != last, |line| line.border_b_1().border_color(super::tokens::hairline(cx)))
                .child(div().w(px(14.)).flex_none().flex().justify_center().child(mark))
                .child(div().flex_1().text_color(theme.foreground).child(row.label))
                .child(div().truncate().text_color(theme.muted_foreground).child(row.value))
        });
        stage_card(cx).w(px(320.)).max_w_full().children(lines).into_any_element()
    }
}
