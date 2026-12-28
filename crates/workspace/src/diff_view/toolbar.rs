//! Above the diff: the counts and change keys, the column headings and the "nothing differs" line.

use gpui_kit::component::button::ButtonVariants as _;
use gpui_kit::component::h_flex;
use gpui_kit::*;
use ui::kit::shell::icon_button::small_icon_button;

use super::{DiffView, STRIP_WIDTH};
use crate::dialogs::dialog_button;
use crate::diff_rows::ROW_HEIGHT;
use crate::drawer::{card, meta_text};

impl DiffView {
    pub(super) fn render_match_banner(&self, line_count: usize, cx: &App) -> impl IntoElement + use<> {
        let palette = ::theme::palette(cx);
        card(cx)
            .flex_row()
            .gap_2()
            .items_center()
            .p_2()
            .mb_2()
            .child(ui::mirai_icon("check").text_color(palette.green))
            .child(div().text_size(ui::kit::tokens::text_ui(cx)).font_weight(FontWeight::MEDIUM).text_color(palette.text).child(if self.server_actions { "Matches the server" } else { "No differences" }))
            .child(div().flex_1().min_w_0().truncate().text_size(ui::kit::tokens::text_ui_sm(cx)).text_color(palette.text_muted).child(format!("{} \u{b7} {line_count} lines", self.shown_path)))
    }

    pub(super) fn render_toolbar(&self, added: usize, removed: usize, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let palette = ::theme::palette(cx);
        h_flex()
            .gap_3()
            .items_center()
            .pb_2()
            .child(meta_text(format!("+{added}"), cx).text_color(palette.green))
            .child(meta_text(format!("\u{2212}{removed}"), cx).text_color(palette.red))
            .child(meta_text(self.change_position_label(), cx))
            .child(small_icon_button("diff-previous", "chevron-up", cx).tooltip("Previous change (Shift+Alt+F5)").on_click(cx.listener(|this, _, _, cx| this.jump_to_change(false, cx))))
            .child(small_icon_button("diff-next", "chevron-down", cx).tooltip("Next change (Alt+F5)").on_click(cx.listener(|this, _, _, cx| this.jump_to_change(true, cx))))
            .child(div().flex_1())
            .child(dialog_button("diff-unified", if self.unified { "Split" } else { "Unified" }).ghost().on_click(cx.listener(|this, _, _, cx| this.toggle_unified(cx))))
            .child(dialog_button("diff-whole-file", if self.whole_file { "Changes only" } else { "Whole file" }).ghost().on_click(cx.listener(|this, _, _, cx| this.toggle_whole_file(cx))))
    }

    pub(super) fn render_headings(&self, cx: &App) -> impl IntoElement + use<> {
        let palette = ::theme::palette(cx);
        h_flex()
            .h(ROW_HEIGHT)
            .border_b_1()
            .border_color(palette.line)
            .text_size(ui::kit::tokens::text_ui_sm(cx))
            .text_color(palette.text_muted)
            .child(div().flex_1().min_w_0().px_2().child(if self.server_actions { "Server" } else { "Before" }))
            .child(div().flex_1().min_w_0().px_2().border_l_1().border_color(palette.line).child(if self.server_actions { "Local" } else { "After" }))
            .child(div().w(STRIP_WIDTH).flex_none())
    }
}
