//! Settings → Voice: the master switch, downloads for Piper, whisper.cpp, voices and models,
//! and the optional ElevenLabs key and voice. Off by default; nothing downloads until you press Download.

use std::cell::RefCell;
use std::time::Duration;

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{Input, InputState};
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenuItem};
use gpui_kit::component::switch::Switch;
use gpui_kit::component::{ActiveTheme as _, Disableable as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use ui::kit::settings::{LineTone, settings_card, settings_page_header, settings_section, status_text};
use voice::{DownloadState, Item, Kind, VoiceConfig};

use crate::settings_kit::CONTROL_HEIGHT;
use crate::settings_view::setting_row;
use crate::MiraiWindow;

thread_local! {
    static KEY_INPUT: RefCell<Option<Entity<InputState>>> = const { RefCell::new(None) };
}

fn key_input(window: &mut Window, cx: &mut Context<MiraiWindow>) -> Entity<InputState> {
    KEY_INPUT.with(|slot| slot.borrow_mut().get_or_insert_with(|| cx.new(|cx| InputState::new(window, cx).placeholder("Paste your ElevenLabs API key").masked(true))).clone())
}

fn edit_config(change: impl FnOnce(&mut VoiceConfig)) {
    let mut config = voice::load();
    change(&mut config);
    voice::save(&config);
}

fn megabytes(bytes: u64) -> String {
    format!("{} MB", bytes / 1_000_000)
}

fn any_download_running() -> bool {
    voice::ITEMS.iter().any(|item| voice::download_state(item.id) == DownloadState::Running)
}

impl MiraiWindow {
    pub(crate) fn render_voice_page(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let config = voice::load();
        let key_input = key_input(window, cx);
        let enabled_switch = Switch::new("voice-enabled").checked(config.enabled).on_click(cx.listener(|_, on: &bool, _, cx| {
            agent::sounds::play(agent::sounds::Sound::Toggle);
            let on = *on;
            edit_config(|config| config.enabled = on);
            cx.notify();
        }));
        let eleven_switch = Switch::new("voice-use-eleven").checked(config.use_eleven).on_click(cx.listener(|_, on: &bool, _, cx| {
            agent::sounds::play(agent::sounds::Sound::Toggle);
            let on = *on;
            edit_config(|config| config.use_eleven = on);
            cx.notify();
        }));
        let test_button = Button::new("voice-test").outline().h(CONTROL_HEIGHT).label("Test").disabled(!config.enabled).on_click(|_, _, _| voice::speak_in_background("Voice is working. This is how replies will sound."));
        let speak_error = voice::last_error();
        let top_rows = vec![
            setting_row("Voice", "Speaker buttons on replies and a mic in the message box. Off until you turn it on.", enabled_switch, cx),
            setting_row("Read with ElevenLabs", "Use your ElevenLabs voice instead of the local Piper voice.", eleven_switch, cx),
            setting_row("Try the voice", if speak_error.is_empty() { "Says one short sentence." } else { speak_error.as_str() }, test_button, cx),
        ];
        let device_rows = self.device_rows(&config, cx);
        let engine_rows =voice::items_of_kind(Kind::Engine).map(|item| self.item_row(item, &config, cx)).collect();
        let voice_rows = voice::items_of_kind(Kind::PiperVoice).map(|item| self.item_row(item, &config, cx)).collect();
        let model_rows = voice::items_of_kind(Kind::WhisperModel).map(|item| self.item_row(item, &config, cx)).collect();
        v_flex()
            .gap_4()
            .child(settings_page_header("Voice", "Hear replies and dictate messages. Local models run on this computer.", div(), cx))
            .child(settings_section("Voice", "", settings_card(top_rows, cx), cx))
            .child(settings_section("Devices", "Pick the microphone and speaker.", settings_card(device_rows, cx), cx))
            .child(settings_section("Programs", "Piper reads aloud, whisper.cpp listens. Download each once.", settings_card(engine_rows, cx), cx))
            .child(settings_section("Reading voices", "Pick one as the default.", settings_card(voice_rows, cx), cx))
            .child(settings_section("Listening models", "Bigger is slower but hears better.", settings_card(model_rows, cx), cx))
            .child(settings_section("ElevenLabs (optional)", "Nicer voices through your own account. The key stays on this computer.", settings_card(self.eleven_rows(&config, &key_input, cx), cx), cx))
    }

    fn item_row(&mut self, item: &'static Item, config: &VoiceConfig, cx: &mut Context<Self>) -> AnyElement {
        let installed = voice::installed(item);
        let selected = match item.kind {
            Kind::PiperVoice => config.piper_voice == item.id,
            Kind::WhisperModel => config.whisper_model == item.id,
            Kind::Engine => false,
        };
        let state = voice::download_state(item.id);
        let status = match &state {
            DownloadState::Running => status_text(format!("Downloading {} of {}", megabytes(voice::bytes_done(item)), megabytes(item.size_bytes)), LineTone::Muted, cx),
            DownloadState::Failed(message) => status_text(format!("Failed: {}", message.lines().next().unwrap_or("error")), LineTone::Danger, cx),
            DownloadState::Idle if installed => status_text(format!("Installed · {}", megabytes(item.size_bytes)), LineTone::Muted, cx),
            DownloadState::Idle => status_text(megabytes(item.size_bytes), LineTone::Muted, cx),
        };
        let mut controls = h_flex().gap_2().items_center().flex_wrap().child(status);
        if state == DownloadState::Running {
            return setting_row(item.name, "", controls, cx);
        }
        if installed && item.kind != Kind::Engine {
            let label = if selected { "Default" } else { "Use" };
            controls = controls.child(Button::new(format!("voice-use-{}", item.id)).outline().h(CONTROL_HEIGHT).label(label).disabled(selected).on_click(cx.listener(move |_, _, _, cx| {
                edit_config(|config| match item.kind {
                    Kind::PiperVoice => config.piper_voice = item.id.to_string(),
                    _ => config.whisper_model = item.id.to_string(),
                });
                cx.notify();
            })));
        }
        controls = if installed {
            controls.child(Button::new(format!("voice-delete-{}", item.id)).outline().h(CONTROL_HEIGHT).text_color(cx.theme().danger).label("Delete").on_click(cx.listener(move |_, _, _, cx| {
                voice::delete(item);
                edit_config(|config| {
                    if config.piper_voice == item.id {
                        config.piper_voice.clear();
                    }
                    if config.whisper_model == item.id {
                        config.whisper_model.clear();
                    }
                });
                cx.notify();
            })))
        } else {
            controls.child(Button::new(format!("voice-download-{}", item.id)).outline().h(CONTROL_HEIGHT).label("Download").on_click(cx.listener(move |this, _, _, cx| {
                voice::start_download(item.id);
                this.watch_downloads(cx);
                cx.notify();
            })))
        };
        setting_row(item.name, "", controls, cx)
    }

    /// Redraws twice a second while a download runs, so the progress moves.
    fn watch_downloads(&mut self, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(Duration::from_millis(500)).await;
                if this.update(cx, |_, cx| cx.notify()).is_err() || !any_download_running() {
                    let _ = this.update(cx, |_, cx| cx.notify());
                    break;
                }
            }
        })
        .detach();
    }

    fn eleven_rows(&mut self, config: &VoiceConfig, key_input: &Entity<InputState>, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let key_saved = !config.eleven_key.is_empty();
        let key_field = h_flex()
            .gap_2()
            .items_center()
            .child(div().w(px(260.)).child(Input::new(key_input).h(CONTROL_HEIGHT)))
            .child(Button::new("voice-key-save").outline().h(CONTROL_HEIGHT).label("Save").on_click(cx.listener({
                let key_input = key_input.clone();
                move |_, _, window, cx| {
                    let key = key_input.read(cx).value().trim().to_string();
                    key_input.update(cx, |input, cx| input.set_value("", window, cx));
                    edit_config(|config| config.eleven_key = key);
                    cx.notify();
                }
            })))
            .when(key_saved, |row| {
                row.child(Button::new("voice-key-clear").outline().h(CONTROL_HEIGHT).text_color(cx.theme().danger).label("Remove").on_click(cx.listener(|_, _, _, cx| {
                    edit_config(|config| config.eleven_key.clear());
                    cx.notify();
                })))
            });
        let (voices, voices_error) = voice::eleven_voices();
        let view = cx.entity();
        let chosen = config.eleven_voice_id.clone();
        let picker_label = if config.eleven_voice_name.is_empty() { "Pick a voice".to_string() } else { config.eleven_voice_name.clone() };
        let picker = Button::new("voice-eleven-picker").outline().h(CONTROL_HEIGHT).label(picker_label).disabled(voices.is_empty()).dropdown_menu(move |menu, _, _| {
            voices.iter().fold(menu, |menu, voice_option| {
                let (id, name, view) = (voice_option.id.clone(), voice_option.name.clone(), view.clone());
                menu.item(PopupMenuItem::new(voice_option.name.clone()).checked(voice_option.id == chosen).on_click(move |_, _, cx| {
                    edit_config(|config| {
                        config.eleven_voice_id = id.clone();
                        config.eleven_voice_name = name.clone();
                    });
                    view.update(cx, |_, cx| cx.notify());
                }))
            })
        });
        let load_voices = Button::new("voice-eleven-load").outline().h(CONTROL_HEIGHT).label("Load voices").disabled(!key_saved).on_click(cx.listener(|this, _, _, cx| {
            voice::fetch_eleven_voices_in_background();
            this.watch_voice_list(cx);
        }));
        let voice_controls = h_flex().gap_2().items_center().flex_wrap().child(picker).child(load_voices);
        vec![
            setting_row("API key", if key_saved { "A key is saved." } else { "From elevenlabs.io, Profile, API keys." }, key_field, cx),
            setting_row("Voice", if voices_error.is_empty() { "Press Load voices, then pick one." } else { voices_error.as_str() }, voice_controls, cx),
        ]
    }

    /// The voice list loads on another thread; redraw a few times until it arrives.
    fn watch_voice_list(&mut self, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            for _ in 0..40 {
                cx.background_executor().timer(Duration::from_millis(500)).await;
                if this.update(cx, |_, cx| cx.notify()).is_err() {
                    break;
                }
            }
        })
        .detach();
    }
}
