//! Bars under the toolbar: a question from the page (dialog, login, camera access) and the HTTP error notice.

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::Input;
use gpui_kit::component::{ActiveTheme as _, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use ui::kit::tokens;

use crate::MiraiWindow;
use crate::browser_pane::http_status_text;

impl MiraiWindow {
    /// The first waiting question of tab `id`, with its input boxes and buttons.
    pub(super) fn render_prompt_bar(&mut self, id: u32, cx: &mut Context<Self>) -> Option<AnyElement> {
        let bar = self.browsers.get(&id)?.prompts.front()?;
        let (title, detail, accept_label, deny_label) = (bar.title.clone(), bar.detail.clone(), bar.accept_label, bar.deny_label);
        let inputs: Vec<AnyElement> = [bar.text_input.clone(), bar.password_input.clone()].into_iter().flatten().map(|input| div().w(px(160.)).child(Input::new(&input)).into_any_element()).collect();
        let theme = cx.theme().clone();
        Some(
            h_flex()
                .w_full()
                .flex_none()
                .min_w_0()
                .px_2()
                .py_1()
                .gap_2()
                .items_center()
                .bg(tokens::sidebar_selected(cx))
                .border_b_1()
                .border_color(ui::synara::inset_border(cx))
                .child(
                    v_flex()
                        .flex_1()
                        .min_w_0()
                        .child(div().text_size(ui::kit::tokens::text_ui_sm(cx)).font_weight(FontWeight::MEDIUM).text_color(theme.foreground).child(title))
                        .child(div().max_h(px(48.)).overflow_hidden().text_size(ui::kit::tokens::text_ui_sm(cx)).text_color(theme.muted_foreground).child(detail)),
                )
                .children(inputs)
                .when(!deny_label.is_empty(), |row| row.child(Button::new("browser-prompt-deny").label(deny_label).on_click(cx.listener(move |this, _, _, cx| this.answer_page_prompt(id, false, cx)))))
                .child(Button::new("browser-prompt-accept").primary().label(accept_label).on_click(cx.listener(move |this, _, _, cx| this.answer_page_prompt(id, true, cx))))
                .into_any_element(),
        )
    }

    /// "This page answered with error 404 (not found)", until dismissed or the next load.
    pub(super) fn render_http_status_notice(&mut self, id: u32, cx: &mut Context<Self>) -> Option<AnyElement> {
        let status = self.browsers.get(&id)?.http_status?;
        let theme = cx.theme().clone();
        Some(
            h_flex()
                .w_full()
                .flex_none()
                .min_w_0()
                .px_2()
                .py_1()
                .gap_1()
                .items_center()
                .bg(tokens::sidebar_selected(cx))
                .child(div().flex_1().min_w_0().truncate().text_size(ui::kit::tokens::text_ui_sm(cx)).text_color(theme.foreground).child(format!("This page answered with error {status} ({}).", http_status_text(status))))
                .child(Button::new("browser-status-dismiss").xsmall().ghost().icon(ui::mirai_icon("close").size(tokens::ICON)).tooltip("Dismiss").on_click(cx.listener(move |this, _, _, cx| this.dismiss_http_status(id, cx))))
                .into_any_element(),
        )
    }
}
