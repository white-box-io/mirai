//! The reviewer's findings under its post, no box: a header (shield, file, "changes asked", counts) and the findings
//! on a tree line, each with a soft tag (Must fix / Should fix / Looks good), the text and its file:line.

use gpui_kit::component::{ActiveTheme as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use team::{Finding, Severity, finding_counts};
use ui::kit::team_pieces::{soft_tag, team_tones, tree_line};

use super::icon;
use crate::MiraiWindow;

impl MiraiWindow {
    pub(super) fn render_review_block(&self, file: &str, findings: &[Finding], cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let tones = team_tones(cx);
        let mono = theme.mono_font_family.clone();
        let header = h_flex()
            .w_full()
            .gap(px(8.))
            .items_center()
            .child(icon("shield", 14., tones.warn))
            .child(div().text_size(ui::kit::scale::TypeStyle::Title.size(cx)).font_weight(FontWeight::SEMIBOLD).child(file.to_string()))
            .child(div().text_size(ui::kit::scale::TypeStyle::Small.size(cx)).font_weight(FontWeight::SEMIBOLD).text_color(tones.warn).child("changes asked"))
            .child(div().flex_1())
            .child(div().font_family(mono.clone()).text_size(ui::kit::scale::TypeStyle::Caption.size(cx)).text_color(tones.faint).child(finding_counts(findings)));
        let rows: Vec<AnyElement> = findings
            .iter()
            .enumerate()
            .map(|(index, finding)| {
                let (color, fill) = match finding.severity {
                    Severity::MustFix => (tones.bad, tones.bad_soft),
                    Severity::ShouldFix => (tones.warn, tones.warn_soft),
                    Severity::LooksGood => (tones.ok, tones.ok_soft),
                };
                let at = finding.at.clone();
                let location = (!at.is_empty()).then(|| {
                    h_flex()
                        .id(SharedString::from(format!("team-finding-{file}-{index}")))
                        .flex_none()
                        .gap(px(4.))
                        .items_center()
                        .cursor_pointer()
                        .child(icon("file", 12., theme.muted_foreground))
                        .child(div().font_family(mono.clone()).text_size(ui::kit::scale::TypeStyle::Caption.size(cx)).text_color(theme.muted_foreground).child(at.clone()))
                        .on_click(cx.listener(move |this, event: &ClickEvent, window, cx| this.open_room_file(&at, event.modifiers().control, window, cx)))
                });
                h_flex()
                    .w_full()
                    .py(px(5.))
                    .gap(px(12.))
                    .items_center()
                    .child(soft_tag(finding.severity.label(), color, fill))
                    .child(div().flex_1().min_w_0().text_size(ui::kit::scale::TypeStyle::Title.size(cx)).text_color(if finding.severity == Severity::LooksGood { theme.muted_foreground } else { theme.foreground }).child(finding.text.clone()))
                    .when_some(location, |row, location| row.child(location))
                    .into_any_element()
            })
            .collect();
        v_flex().w_full().gap(px(6.)).child(header).child(tree_line(rows, cx)).into_any_element()
    }
}
