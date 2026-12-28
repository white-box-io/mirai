//! Inline audio player UI with waveform scrubbing, play/pause, seek, volume, and speed controls.

pub mod player;

use std::cell::Cell;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{ActiveTheme as _, Sizable as _, StyledExt as _, h_flex, v_flex};
use gpui_kit::*;

use crate::toolbar::{format_file_size, render_toolbar};
use crate::view::MediaView;
use player::{AudioController, AudioSummary};

const SPEEDS: [f32; 4] = [1.0, 1.25, 1.5, 2.0];

pub struct AudioState {
    path: PathBuf,
    summary: Option<Result<AudioSummary, String>>,
    controller: AudioController,
    wave_bounds: Rc<Cell<Bounds<Pixels>>>,
    muted: bool,
    last_unmuted_volume: f32,
    poll_task: Option<Task<()>>,
}

impl AudioState {
    pub fn new(path: PathBuf, window: &mut Window, cx: &mut Context<MediaView>) -> Self {
        let controller = AudioController::spawn(path.clone());
        let mut state = Self {
            path,
            summary: None,
            controller,
            wave_bounds: Rc::new(Cell::new(Bounds::default())),
            muted: false,
            last_unmuted_volume: 1.0,
            poll_task: None,
        };
        state.spawn_analyze(window, cx);
        state
    }

    pub fn pause(&mut self) {
        self.controller.pause();
        self.poll_task = None;
    }

    pub fn stop(&mut self) {
        self.controller.pause();
        self.poll_task = None;
    }

    fn spawn_analyze(&mut self, window: &mut Window, cx: &mut Context<MediaView>) {
        let path = self.path.clone();
        cx.spawn_in(window, async move |this, cx| {
            let result = cx.background_spawn(async move { player::analyze_audio(&path) }).await;
            let _ = this.update(cx, |view, cx| {
                view.set_audio_summary(result);
                cx.notify();
            });
        })
        .detach();
    }

    pub fn set_summary(&mut self, result: Result<AudioSummary, String>) {
        self.summary = Some(result);
    }

    fn toggle_play(&mut self, cx: &mut Context<MediaView>) {
        if self.controller.is_playing() {
            self.controller.pause();
            self.poll_task = None;
        } else {
            self.controller.play();
            self.ensure_poll(cx);
        }
        cx.notify();
    }

    fn ensure_poll(&mut self, cx: &mut Context<MediaView>) {
        if self.poll_task.is_some() {
            return;
        }
        self.poll_task = Some(cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(Duration::from_millis(100)).await;
                let keep_going = this
                    .update(cx, |view, cx| {
                        let playing = view.as_audio_mut().is_some_and(|audio| audio.controller.is_playing());
                        cx.notify();
                        if !playing
                            && let Some(audio) = view.as_audio_mut()
                        {
                            audio.poll_task = None;
                        }
                        playing
                    })
                    .unwrap_or(false);
                if !keep_going {
                    break;
                }
            }
        }));
    }

    fn seek_from_x(&mut self, mouse_x: Pixels) {
        let Some(Ok(summary)) = &self.summary else { return };
        if summary.duration_secs <= 0.0 {
            return;
        }
        let bounds = self.wave_bounds.get();
        let width = f32::from(bounds.size.width);
        if width <= 1.0 {
            return;
        }
        let ratio = ((f32::from(mouse_x - bounds.origin.x)) / width).clamp(0.0, 1.0) as f64;
        self.controller.seek(ratio * summary.duration_secs);
    }

    fn cycle_speed(&mut self) {
        let current = self.controller.speed();
        let next = SPEEDS.iter().copied().find(|&s| s > current + 0.05).unwrap_or(SPEEDS[0]);
        self.controller.set_speed(next);
    }

    fn toggle_mute(&mut self) {
        if self.muted {
            self.muted = false;
            self.controller.set_volume(self.last_unmuted_volume.max(0.2));
        } else {
            let current = self.controller.volume();
            if current > 0.01 {
                self.last_unmuted_volume = current;
            }
            self.muted = true;
            self.controller.set_volume(0.0);
        }
    }

    fn adjust_volume(&mut self, delta: f32) {
        let next = (self.controller.volume() + delta).clamp(0.0, 1.0);
        self.muted = next <= 0.01;
        if !self.muted {
            self.last_unmuted_volume = next;
        }
        self.controller.set_volume(next);
    }

    pub fn render(&self, cx: &mut Context<MediaView>) -> AnyElement {
        let subtitle = self.subtitle();
        let toolbar = render_toolbar(&self.path, subtitle, Vec::new(), cx);
        let body = self.render_player(cx);
        v_flex()
            .id("media-audio-root")
            .size_full()
            .min_h_0()
            .bg(cx.theme().background)
            .on_key_down(cx.listener(|view, event: &KeyDownEvent, _, cx| {
                if event.keystroke.key == "space"
                    && let Some(audio) = view.as_audio_mut()
                {
                    audio.toggle_play(cx);
                    cx.stop_propagation();
                }
            }))
            .child(toolbar)
            .child(body)
            .into_any_element()
    }

    fn subtitle(&self) -> Option<String> {
        let summary = self.summary.as_ref()?.as_ref().ok()?;
        let ch_label = match summary.channels {
            1 => "Mono".to_string(),
            2 => "Stereo".to_string(),
            n => format!("{n} ch"),
        };
        Some(format!("{} Hz \u{2022} {} \u{2022} {}", summary.sample_rate, ch_label, format_file_size(summary.size_bytes)))
    }

    fn render_player(&self, cx: &mut Context<MediaView>) -> AnyElement {
        let theme = cx.theme();
        let file_name = self.path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "Audio".to_string());
        let playing = self.controller.is_playing();
        let duration = self.summary.as_ref().and_then(|res| res.as_ref().ok()).map(|s| s.duration_secs).unwrap_or(0.0);
        let pos = self.controller.position_secs().min(if duration > 0.0 { duration } else { f64::MAX });
        let progress = if duration > 0.0 { (pos / duration).clamp(0.0, 1.0) as f32 } else { 0.0 };

        let peaks: Vec<f32> = match &self.summary {
            Some(Ok(summary)) => summary.peaks.as_ref().clone(),
            _ => vec![0.15; player::WAVEFORM_BARS],
        };

        let primary = theme.ring;
        let muted_bar = theme.muted_foreground.opacity(0.35);
        let bounds_cell = self.wave_bounds.clone();
        let waveform = div()
            .id("media-audio-waveform")
            .relative()
            .w_full()
            .h(px(72.))
            .cursor_pointer()
            .on_mouse_down(MouseButton::Left, cx.listener(|view, event: &MouseDownEvent, _, cx| {
                if let Some(audio) = view.as_audio_mut() {
                    audio.seek_from_x(event.position.x);
                    cx.notify();
                }
            }))
            .child(
                canvas(
                    move |bounds, _, _| {
                        bounds_cell.set(bounds);
                    },
                    move |bounds, _, window, _| draw_waveform(bounds, &peaks, progress, primary, muted_bar, window),
                )
                .size_full(),
            );

        let play_icon = if playing { "pause" } else { "play" };
        let vol_icon = if self.muted || self.controller.volume() <= 0.01 { "volume-x" } else { "volume" };
        let vol_pct = (self.controller.volume() * 100.0).round() as u32;
        let speed_label = format!("{:.2}x", self.controller.speed()).trim_end_matches('0').trim_end_matches('.').to_string() + "x";
        let speed_label = if speed_label.ends_with("xx") { speed_label.trim_end_matches('x').to_string() } else { speed_label };

        let controls = h_flex()
            .w_full()
            .items_center()
            .gap_2()
            .child(
                Button::new("audio-play-pause")
                    .primary()
                    .icon(ui::mirai_icon(play_icon).size(ui::kit::tokens::ICON_14))
                    .label(if playing { "Pause" } else { "Play" })
                    .on_click(cx.listener(|view, _, _, cx| {
                        if let Some(audio) = view.as_audio_mut() {
                            audio.toggle_play(cx);
                        }
                    })),
            )
            .child(
                Button::new("audio-restart")
                    .ghost()
                    .small()
                    .icon(ui::mirai_icon("stop").size(ui::kit::tokens::ICON_14))
                    .tooltip("Stop and reset")
                    .on_click(cx.listener(|view, _, _, cx| {
                        if let Some(audio) = view.as_audio_mut() {
                            audio.pause();
                            audio.controller.seek(0.0);
                            cx.notify();
                        }
                    })),
            )
            .child(div().text_size(ui::kit::tokens::text_ui_sm(cx)).text_color(theme.muted_foreground).child(format!("{} / {}", format_time(pos), format_time(duration))))
            .child(div().flex_1())
            .child(
                Button::new("audio-speed")
                    .ghost()
                    .small()
                    .label(speed_label)
                    .tooltip("Playback speed")
                    .on_click(cx.listener(|view, _, _, cx| {
                        if let Some(audio) = view.as_audio_mut() {
                            audio.cycle_speed();
                            cx.notify();
                        }
                    })),
            )
            .child(
                Button::new("audio-mute")
                    .ghost()
                    .small()
                    .icon(ui::mirai_icon(vol_icon).size(ui::kit::tokens::ICON_14))
                    .tooltip("Mute / unmute")
                    .on_click(cx.listener(|view, _, _, cx| {
                        if let Some(audio) = view.as_audio_mut() {
                            audio.toggle_mute();
                            cx.notify();
                        }
                    })),
            )
            .child(
                Button::new("audio-vol-down")
                    .ghost()
                    .small()
                    .icon(ui::mirai_icon("minus").size(ui::kit::tokens::ICON_12))
                    .tooltip("Volume down")
                    .on_click(cx.listener(|view, _, _, cx| {
                        if let Some(audio) = view.as_audio_mut() {
                            audio.adjust_volume(-0.15);
                            cx.notify();
                        }
                    })),
            )
            .child(div().min_w(px(34.)).text_center().text_size(ui::kit::tokens::text_ui_sm(cx)).text_color(theme.muted_foreground).child(format!("{vol_pct}%")))
            .child(
                Button::new("audio-vol-up")
                    .ghost()
                    .small()
                    .icon(ui::mirai_icon("plus").size(ui::kit::tokens::ICON_12))
                    .tooltip("Volume up")
                    .on_click(cx.listener(|view, _, _, cx| {
                        if let Some(audio) = view.as_audio_mut() {
                            audio.adjust_volume(0.15);
                            cx.notify();
                        }
                    })),
            );

        let err_msg = self.controller.error().or_else(|| self.summary.as_ref().and_then(|res| res.as_ref().err().cloned()));
        let card = v_flex()
            .w(px(620.))
            .max_w_full()
            .p_6()
            .gap_4()
            .bg(theme.secondary)
            .border_1()
            .border_color(theme.border)
            .rounded(ui::kit::tokens::radius_2xl())
            .child(div().text_size(ui::kit::tokens::text_ui(cx)).font_semibold().text_color(theme.foreground).truncate().child(file_name))
            .child(waveform)
            .child(controls)
            .children(err_msg.map(|err| div().text_size(ui::kit::tokens::text_ui_sm(cx)).text_color(theme.danger).child(err)));

        v_flex().flex_1().min_h_0().items_center().justify_center().p_6().child(card).into_any_element()
    }
}

fn draw_waveform(bounds: Bounds<Pixels>, peaks: &[f32], progress: f32, active: Hsla, inactive: Hsla, window: &mut Window) {
    let w = f32::from(bounds.size.width);
    let h = f32::from(bounds.size.height);
    if w <= 0.0 || h <= 0.0 || peaks.is_empty() {
        return;
    }
    let count = peaks.len();
    let step = w / count as f32;
    let bar_w = (step * 0.65).max(1.5);
    let center_y = f32::from(bounds.origin.y) + h * 0.5;
    let played_bars = (progress * count as f32) as usize;
    for (i, &peak) in peaks.iter().enumerate() {
        let bar_h = (peak * h * 0.9).max(3.0);
        let x = f32::from(bounds.origin.x) + i as f32 * step;
        let y = center_y - bar_h * 0.5;
        let color = if i <= played_bars && progress > 0.0 { active } else { inactive };
        window.paint_quad(fill(Bounds::new(point(px(x), px(y)), size(px(bar_w), px(bar_h))), color));
    }
}

pub fn format_time(secs: f64) -> String {
    let total = secs.max(0.0).floor() as u64;
    let hours = total / 3600;
    let mins = (total % 3600) / 60;
    let s = total % 60;
    if hours > 0 {
        format!("{hours}:{mins:02}:{s:02}")
    } else {
        format!("{mins:02}:{s:02}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn formats_seconds_and_hours() {
        assert_eq!(format_time(0.0), "00:00");
        assert_eq!(format_time(65.9), "01:05");
        assert_eq!(format_time(3661.0), "1:01:01");
    }
}
