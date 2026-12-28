//! Above the message box: task chain steps that waited through a restart, with Continue and Drop.

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{ActiveTheme as _, Sizable as _, h_flex};
use gpui_kit::*;
use hub::HubCall;

use crate::MiraiWindow;

pub(crate) fn steps_word(count: usize) -> String {
    if count == 1 { "1 chain step".into() } else { format!("{count} chain steps") }
}

impl MiraiWindow {
    pub(crate) fn render_paused_chains(&self, thread_id: &str, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let paused = self.hub.read().paused_chains_for(thread_id);
        let muted = cx.theme().muted_foreground;
        paused
            .into_iter()
            .map(|(chain_id, waiting)| {
                let resume_id = chain_id.clone();
                let drop_id = chain_id.clone();
                let resume = Button::new(SharedString::from(format!("chain-continue-{chain_id}"))).primary().small().label("Continue").on_click(cx.listener(move |this, _, _, cx| this.answer_paused_chain(HubCall::ResumeChain { chain_id: resume_id.clone() }, cx)));
                let drop = Button::new(SharedString::from(format!("chain-drop-{chain_id}"))).ghost().small().label("Drop").on_click(cx.listener(move |this, _, _, cx| this.answer_paused_chain(HubCall::DropChain { chain_id: drop_id.clone() }, cx)));
                let line = h_flex()
                    .w_full()
                    .px(px(10.))
                    .py(px(6.))
                    .gap_2()
                    .items_center()
                    .text_size(ui::kit::tokens::text_ui_sm(cx))
                    .text_color(muted)
                    .child(ui::mirai_icon("info"))
                    .child(div().flex_1().min_w_0().truncate().child(format!("{} waiting since Mirai restarted", steps_word(waiting))))
                    .child(resume)
                    .child(drop);
                ui::chat_card(cx).child(line).into_any_element()
            })
            .collect()
    }

    fn answer_paused_chain(&mut self, call: HubCall, cx: &mut Context<Self>) {
        let hub = self.hub.clone();
        cx.spawn(async move |this, cx| {
            let answer = hub.call(call).await;
            if let Ok(answer) = &answer
                && let Some(problem) = answer.get("error").and_then(|error| error.as_str())
            {
                hub.read().notice.replace(format!("Task chain: {problem}"));
            }
            let _ = this.update(cx, |_, cx| cx.notify());
        })
        .detach();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn counts_read_as_words() {
        assert_eq!(steps_word(1), "1 chain step");
        assert_eq!(steps_word(3), "3 chain steps");
    }
}
