//! User agent: pick how this tab introduces itself to sites. The page reloads with the new one.

use std::collections::HashMap;
use std::sync::Mutex;

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{WindowExt as _, v_flex};
use gpui_kit::*;

use super::user_agent_list::{CHOICES, selected_index};
use super::close_footer;
use crate::MiraiWindow;
use crate::window_notices::NoticeExt as _;

/// The browser's own user agent of each tab, remembered before the first change so Default can restore it.
static ORIGINALS: Mutex<Option<HashMap<u32, String>>> = Mutex::new(None);

fn remember_original(id: u32, current: &str) {
    let mut originals = ORIGINALS.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    originals.get_or_insert_with(HashMap::new).entry(id).or_insert_with(|| current.to_string());
}

fn original_of(id: u32) -> Option<String> {
    ORIGINALS.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).as_ref().and_then(|originals| originals.get(&id).cloned())
}

pub(super) fn forget(id: u32) {
    if let Some(originals) = ORIGINALS.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).as_mut() {
        originals.remove(&id);
    }
}

impl MiraiWindow {
    pub(crate) fn browser_tool_user_agent(&mut self, id: u32, window: &mut Window, cx: &mut Context<Self>) {
        let Some(engine) = self.tool_engine(id) else { return };
        let current = engine.user_agent().unwrap_or_default();
        remember_original(id, &current);
        let selected = original_of(id).filter(|original| *original == current).map_or_else(|| selected_index(&current), |_| 0);
        let view = cx.entity();
        window.open_dialog(cx, move |dialog, _, _| {
            let rows = CHOICES.iter().enumerate().map(|(index, choice)| {
                let view = view.clone();
                let label = if index == selected { format!("\u{2713}  {}", choice.label) } else { format!("     {}", choice.label) };
                let button = Button::new(("user-agent-choice", index)).label(label).w_full();
                let button = if index == selected { button.primary() } else { button.outline() };
                button.on_click(move |_, window, cx| {
                    view.update(cx, |this, cx| this.apply_user_agent(id, index, cx));
                    window.close_dialog(cx);
                })
            });
            dialog.title("User agent").w(px(420.)).child(v_flex().gap_2().children(rows)).footer(close_footer())
        });
    }

    fn apply_user_agent(&mut self, id: u32, index: usize, cx: &mut Context<Self>) {
        let Some(engine) = self.tool_engine(id) else { return };
        let choice = &CHOICES[index];
        let text = if index == 0 { original_of(id).unwrap_or_default() } else { choice.text.to_string() };
        if text.is_empty() || !engine.set_user_agent(&text) {
            self.hub.read_notice("Could not change the user agent".to_string());
            return;
        }
        engine.reload();
        self.hub.read_notice(format!("User agent: {}", choice.label));
        cx.notify();
    }
}
