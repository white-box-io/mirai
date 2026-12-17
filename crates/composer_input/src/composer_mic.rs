//! The mic button in the message box: click to record, click again to stop (or hold right Ctrl, see
//! `push_to_talk`); the dictated words are added to the end of the draft. Absent while voice is off.
//! While recording, live bars follow the voice; while transcribing, a wave runs across them.

use std::time::Duration;

use agent::sounds::{Sound, play};
use gpui_kit::component::input::TextareaState;
use gpui_kit::component::theme::Theme;
use gpui_kit::*;
use ui::kit::tokens;
use voice::ListenState;

use crate::mic_wave;

const LISTENING_TICK: Duration = Duration::from_millis(60);
const TRANSCRIBING_TICK: Duration = Duration::from_millis(200);

/// None while voice is off. `composer` is the message box's text field.
pub fn mic_button(composer: &Entity<TextareaState>, theme: &Theme) -> Option<AnyElement> {
    if !voice::is_enabled() {
        return None;
    }
    let state = voice::listen_state();
    let composer = composer.clone();
    let border = match state {
        ListenState::Listening => theme.danger,
        _ => ui::synara::hairline(theme),
    };
    Some(
        div()
            .id("composer-mic")
            .h(tokens::CHIP_HEIGHT)
            .min_w(tokens::CHIP_HEIGHT)
            .px(px(if is_busy(&state) { 8. } else { 0. }))
            .flex()
            .items_center()
            .justify_center()
            .gap(px(6.))
            .border_1()
            .border_color(border)
            .rounded(tokens::button_radius())
            .cursor_pointer()
            .hover(|style| style.bg(theme.secondary_hover))
            .child(mic_content(&state, theme))
            .tooltip(move |window, cx| gpui_kit::component::tooltip::Tooltip::new(tooltip_text(&voice::listen_state())).build(window, cx))
            .on_click(move |_, window, cx| {
                toggle_dictation(&composer, window, cx);
                window.refresh();
            })
            .into_any_element(),
    )
}

fn is_busy(state: &ListenState) -> bool {
    matches!(state, ListenState::Listening | ListenState::Transcribing)
}

fn mic_content(state: &ListenState, theme: &Theme) -> AnyElement {
    match state {
        ListenState::Listening => div().flex().gap(px(6.)).items_center().child(mic_wave::listening_bars(theme)).child(stop_square(theme)).into_any_element(),
        ListenState::Transcribing => mic_wave::transcribing_bars(theme),
        ListenState::Failed(_) => ui::mirai_icon("mic-off").size(px(14.)).text_color(theme.danger).into_any_element(),
        ListenState::Idle => ui::mirai_icon("mic").size(px(14.)).text_color(theme.muted_foreground).into_any_element(),
    }
}

fn stop_square(theme: &Theme) -> Div {
    div().size(px(7.)).rounded(px(1.)).bg(theme.danger)
}

fn tooltip_text(state: &ListenState) -> String {
    match state {
        ListenState::Idle => "Dictate: click, or hold right Ctrl".to_string(),
        ListenState::Listening => "Listening. Click or let go of right Ctrl to stop.".to_string(),
        ListenState::Transcribing => "Turning speech into text…".to_string(),
        ListenState::Failed(message) => format!("Dictation failed: {message}"),
    }
}

/// Click: start when idle, stop when recording, nothing while transcribing.
pub fn toggle_dictation(composer: &Entity<TextareaState>, window: &Window, cx: &mut App) {
    match voice::listen_state() {
        ListenState::Listening => stop_dictation(),
        ListenState::Transcribing => {}
        _ => start_dictation(composer, window, cx),
    }
}

pub fn start_dictation(composer: &Entity<TextareaState>, window: &Window, cx: &mut App) {
    if is_busy(&voice::listen_state()) {
        return;
    }
    mic_wave::clear_levels();
    voice::start_listening();
    play(Sound::MicStart);
    watch_dictation(composer.clone(), window, cx);
}

pub fn stop_dictation() {
    if voice::listen_state() == ListenState::Listening {
        voice::stop_listening_and_transcribe();
        play(Sound::MicStop);
    }
}

/// Redraws while recording (so the bars move) and on every state change; adds the words to the draft.
fn watch_dictation(composer: Entity<TextareaState>, window: &Window, cx: &mut App) {
    let window_handle = window.window_handle();
    cx.spawn(async move |cx| {
        let mut shown = voice::listen_state();
        loop {
            let tick = if shown == ListenState::Listening { LISTENING_TICK } else { TRANSCRIBING_TICK };
            cx.background_executor().timer(tick).await;
            let state = voice::listen_state();
            let words = voice::take_dictation();
            let finished = matches!(state, ListenState::Idle | ListenState::Failed(_));
            if state == ListenState::Listening {
                mic_wave::push_level(voice::input_level());
            }
            if let ListenState::Failed(_) = state {
                play(Sound::Error);
            }
            let redraw = words.is_some() || state != shown || state == ListenState::Listening;
            if redraw {
                let composer = composer.clone();
                let _ = window_handle.update(cx, |_, window, cx| {
                    if let Some(words) = words {
                        add_words_to_draft(&composer, words, window, cx);
                        play(Sound::DictationDone);
                    }
                    window.refresh();
                });
            }
            shown = state;
            if finished {
                break;
            }
        }
    })
    .detach();
}

fn add_words_to_draft(composer: &Entity<TextareaState>, words: String, window: &mut Window, cx: &mut App) {
    composer.update(cx, |input, cx| {
        let draft = input.value().to_string();
        let joined = if draft.trim().is_empty() { words } else { format!("{} {words}", draft.trim_end()) };
        input.set_value(joined, window, cx);
    });
}
