//! Hold right Ctrl to dictate, let go to stop. GPUI does not tell left from right Ctrl, so a light
//! timer reads the key's state from Windows while Mirai's window is in front.
//! A short tap (Ctrl+C and the like) never starts a recording: the key must be held a moment first.

use std::time::{Duration, Instant};

use gpui_kit::component::input::TextareaState;
use gpui_kit::*;

use crate::composer_mic;

const POLL: Duration = Duration::from_millis(40);
const HOLD_BEFORE_START: Duration = Duration::from_millis(280);

/// Starts the watcher for this window; it ends when the window closes.
pub fn watch_right_ctrl(composer: Entity<TextareaState>, window: &Window, cx: &mut App) {
    let window_handle = window.window_handle();
    cx.spawn(async move |cx| {
        let mut held_since: Option<Instant> = None;
        let mut recording_by_hold = false;
        loop {
            cx.background_executor().timer(POLL).await;
            let down = right_ctrl_down() && ui::animation_gate::window_active() && voice::is_enabled();
            held_since = if down { held_since.or(Some(Instant::now())) } else { None };
            let held_long = held_since.is_some_and(|since| since.elapsed() >= HOLD_BEFORE_START);
            let window_open = if held_long && !recording_by_hold {
                recording_by_hold = true;
                let composer = composer.clone();
                window_handle.update(cx, |_, window, cx| {
                    composer_mic::start_dictation(&composer, window, cx);
                    window.refresh();
                })
            } else if !down && recording_by_hold {
                recording_by_hold = false;
                window_handle.update(cx, |_, window, _| {
                    composer_mic::stop_dictation();
                    window.refresh();
                })
            } else {
                window_handle.update(cx, |_, _, _| {})
            };
            if window_open.is_err() {
                break;
            }
        }
    })
    .detach();
}

#[cfg(windows)]
fn right_ctrl_down() -> bool {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_RCONTROL};
    // The high bit is set while the key is down.
    unsafe { GetAsyncKeyState(i32::from(VK_RCONTROL)) as u16 & 0x8000 != 0 }
}

#[cfg(not(windows))]
fn right_ctrl_down() -> bool {
    false
}
