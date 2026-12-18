//! Reading replies aloud: the speaker button on a reply, the per-thread "read replies" toggle in the thread
//! header, and the automatic reading when a toggled thread finishes a reply. All of it vanishes while voice is off.

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

use agent::thread::ChatItem;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::Sizable as _;
use gpui_kit::*;

/// A speaker under a reply. None while voice is off.
pub fn speak_button(thread_id: &str, index: usize, reply: &str) -> Option<AnyElement> {
    if !voice::is_enabled() {
        return None;
    }
    let reply = reply.to_string();
    Some(
        Button::new(SharedString::from(format!("{thread_id}-speak-{index}")))
            .ghost()
            .with_size(ui::ICON_BUTTON)
            .icon(ui::mirai_icon("volume"))
            .tooltip("Read aloud")
            .on_click(move |_, _, _| voice::speak_in_background(&reply))
            .into_any_element(),
    )
}

const MAX_REMEMBERED_THREADS: usize = 256;
static NEXT_SEEN: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

fn was_running() -> &'static Mutex<HashMap<String, (bool, u64)>> {
    static MAP: OnceLock<Mutex<HashMap<String, (bool, u64)>>> = OnceLock::new();
    MAP.get_or_init(Default::default)
}

fn remember_running(thread_id: &str, running: bool) -> Option<bool> {
    let seen = NEXT_SEEN.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let mut map = was_running().lock().ok()?;
    let before = map.insert(thread_id.to_string(), (running, seen)).map(|(was, _)| was);
    while map.len() > MAX_REMEMBERED_THREADS {
        let oldest = map.iter().min_by_key(|(_, (_, at))| *at).map(|(id, _)| id.clone());
        let Some(oldest) = oldest else { break };
        map.remove(&oldest);
    }
    Some(before?)
}

/// Call on every sync of a chat. When a toggled thread goes from running to idle, says its last reply.
pub fn auto_read(thread_id: &str, items: &[ChatItem], running: bool) {
    let before = remember_running(thread_id, running);
    if before != Some(true) || running || !voice::thread_reads(thread_id) {
        return;
    }
    if let Some(ChatItem::Agent(reply)) = items.iter().rev().find(|item| matches!(item, ChatItem::Agent(_))) {
        voice::speak_in_background(reply);
    }
}
