//! The quiet screen of a thread with no messages: a title and a few starter prompts.
//! A starter fills the message box and focuses it; it never sends.

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::v_flex;
use gpui_kit::*;
use ui::kit::tokens;

use crate::MiraiWindow;

const STARTERS: [(&str, &str); 4] = [
    ("Explain this project", "Explain this project: what it does, how it is structured, and where to start reading."),
    ("Find bugs in the open file", "Read the file I have open in the editor and look for bugs. Explain each one and suggest a fix."),
    ("Write tests", "Write tests for the code I am working on. Cover the normal case and the edge cases."),
    ("Review my changes", "Review my uncommitted changes. Point out bugs, risks and missing tests."),
];

impl MiraiWindow {
    pub(crate) fn render_starter_chips(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let palette = ::theme::palette(cx);
        let chips = STARTERS.iter().enumerate().map(|(index, (label, prompt))| {
            let prompt = *prompt;
            Button::new(SharedString::from(format!("starter-chip-{index}")))
                .ghost()
                .w_full()
                .h(px(30.))
                .rounded(tokens::radius_md())
                .bg(palette.raised)
                .border_1()
                .border_color(palette.line)
                .text_color(palette.text_soft)
                .hover(move |chip| chip.bg(palette.hover).text_color(palette.text))
                .label(*label)
                .on_click(cx.listener(move |this, _, window, cx| this.set_composer_text(prompt.to_string(), window, cx)))
        });
        v_flex().w_full().max_w(px(320.)).gap(px(4.)).children(chips)
    }

    /// Title, one muted line, and the starter prompts.
    pub(crate) fn render_empty_thread(&self, ready: bool, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let palette = ::theme::palette(cx);
        let note = if ready { "Ask a question, or start from one of these." } else { "Opening a session…" };
        v_flex()
            .flex_1()
            .min_h_0()
            .items_center()
            .justify_center()
            .px(px(16.))
            .gap(px(12.))
            .child(crate::mirai_mark::mirai_mark(px(36.), cx).opacity(0.8))
            .child(div().text_size(tokens::TEXT_LG).font_weight(FontWeight::SEMIBOLD).text_color(palette.text).child("What can I help with?"))
            .child(div().text_size(tokens::text_ui_sm(cx)).text_color(palette.text_muted).child(note))
            .child(self.render_starter_chips(cx))
    }
}
