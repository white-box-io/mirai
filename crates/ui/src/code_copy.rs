//! The small copy icon in the corner of a chat code block: copies the raw code, shows a check for a moment.

use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::time::Duration;

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::Sizable as _;
use gpui_kit::*;

const CHECK_TIME: Duration = Duration::from_millis(1500);

/// Same code in two blocks shares the check state, which is harmless.
fn state_key(code: &str) -> SharedString {
    let mut hasher = DefaultHasher::new();
    code.hash(&mut hasher);
    SharedString::from(format!("code-copied-{:x}", hasher.finish()))
}

pub fn code_copy_button(code: String, window: &mut Window, cx: &mut App) -> AnyElement {
    let copied = window.use_keyed_state(state_key(&code), cx, |_, _| false);
    let is_copied = *copied.read(cx);
    let button_id = SharedString::from(format!("{}-button", state_key(&code)));
    Button::new(button_id)
        .ghost()
        .xsmall()
        .icon(crate::mirai_icon(if is_copied { "check" } else { "copy" }))
        .tooltip("Copy code")
        .on_click(move |_, _, cx| {
            agent::sounds::play(agent::sounds::Sound::Copied);
            cx.write_to_clipboard(ClipboardItem::new_string(code.clone()));
            show_check(&copied, cx);
        })
        .into_any_element()
}

fn show_check(copied: &Entity<bool>, cx: &mut App) {
    copied.update(cx, |value, cx| {
        *value = true;
        cx.notify();
    });
    let copied = copied.clone();
    cx.spawn(async move |cx| {
        cx.background_executor().timer(CHECK_TIME).await;
        let _ = copied.update(cx, |value, cx| {
            *value = false;
            cx.notify();
        });
    })
    .detach();
}
