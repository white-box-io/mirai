//! User agent: how this tab introduces itself to sites, picked from a submenu of the Tools menu.
//! The page reloads with the new one; Default brings back the browser's own.

use std::collections::HashMap;
use std::sync::Mutex;

use gpui_kit::*;

use super::user_agent_list::{CHOICES, selected_index};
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

/// The names the submenu lists, Default first.
pub(crate) fn user_agent_labels() -> Vec<&'static str> {
    CHOICES.iter().map(|choice| choice.label).collect()
}

impl MiraiWindow {
    /// Which entry of `user_agent_labels` this tab uses now (0 = Default).
    pub(crate) fn browser_user_agent_index(&self, id: u32) -> usize {
        let Some(engine) = self.tool_engine(id) else { return 0 };
        let current = engine.user_agent().unwrap_or_default();
        remember_original(id, &current);
        if original_of(id).is_some_and(|original| original == current) { 0 } else { selected_index(&current) }
    }

    pub(crate) fn browser_tool_set_user_agent(&mut self, id: u32, index: usize, cx: &mut Context<Self>) {
        let Some(engine) = self.tool_engine(id) else { return };
        let Some(choice) = CHOICES.get(index) else { return };
        remember_original(id, &engine.user_agent().unwrap_or_default());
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
