//! Encode / decode dialog with tabs: Base64, URL, Timestamp. Type in the top box, press Encode or Decode.

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{Textarea, TextareaState};
use gpui_kit::component::{ActiveTheme as _, WindowExt as _, h_flex, v_flex};
use gpui_kit::*;

use super::encoders::{base64_decode, base64_encode, url_decode, url_encode};
use super::timestamp::{dates_to_timestamp, timestamp_to_dates};
use crate::MiraiWindow;
use crate::settings_kit::{segment, segment_track};
use crate::browser::tools::dev::close_footer;

#[derive(Clone, Copy, PartialEq)]
enum Mode {
    Base64,
    Url,
    Timestamp,
}

const MODES: [(&str, Mode); 3] = [("Base64", Mode::Base64), ("URL", Mode::Url), ("Timestamp", Mode::Timestamp)];

impl Mode {
    fn encode_label(self) -> &'static str {
        if self == Mode::Timestamp { "Date to Unix" } else { "Encode" }
    }

    fn decode_label(self) -> &'static str {
        if self == Mode::Timestamp { "Unix to date" } else { "Decode" }
    }

    fn encode(self, text: &str) -> Result<String, String> {
        match self {
            Mode::Base64 => Ok(base64_encode(text)),
            Mode::Url => Ok(url_encode(text)),
            Mode::Timestamp => dates_to_timestamp(text),
        }
    }

    fn decode(self, text: &str) -> Result<String, String> {
        match self {
            Mode::Base64 => base64_decode(text),
            Mode::Url => url_decode(text),
            Mode::Timestamp => timestamp_to_dates(text),
        }
    }
}

struct EncodeView {
    mode: Mode,
    input: Entity<TextareaState>,
    output: Entity<TextareaState>,
    error: Option<String>,
}

impl EncodeView {
    fn run(&mut self, encode: bool, window: &mut Window, cx: &mut Context<Self>) {
        let text = self.input.read(cx).value().to_string();
        let result = if encode { self.mode.encode(&text) } else { self.mode.decode(&text) };
        let (shown, error) = match result {
            Ok(text) => (text, None),
            Err(message) => (String::new(), Some(message)),
        };
        self.output.update(cx, |output, cx| output.set_value(shown, window, cx));
        self.error = error;
        cx.notify();
    }

    fn copy_output(&mut self, cx: &mut Context<Self>) {
        let text = self.output.read(cx).value().to_string();
        if !text.is_empty() {
            cx.write_to_clipboard(ClipboardItem::new_string(text));
        }
    }

    fn pick_mode(&mut self, mode: Mode, cx: &mut Context<Self>) {
        self.mode = mode;
        self.error = None;
        cx.notify();
    }
}

impl Render for EncodeView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let muted = cx.theme().muted_foreground;
        let danger = cx.theme().danger;
        let mut track = segment_track(cx);
        for (index, (label, mode)) in MODES.iter().enumerate() {
            let mode = *mode;
            track = track.child(segment(("encode-tab", index), mode == self.mode, cx).child(*label).on_click(cx.listener(move |this, _, _, cx| this.pick_mode(mode, cx))));
        }
        let tabs = h_flex().child(track);
        let actions = h_flex()
            .gap_2()
            .child(Button::new("encode-run").label(self.mode.encode_label()).primary().h(px(28.)).on_click(cx.listener(|this, _, window, cx| this.run(true, window, cx))))
            .child(Button::new("decode-run").label(self.mode.decode_label()).outline().h(px(28.)).on_click(cx.listener(|this, _, window, cx| this.run(false, window, cx))))
            .child(Button::new("encode-copy").label("Copy").outline().h(px(28.)).on_click(cx.listener(|this, _, _, cx| this.copy_output(cx))));
        let hint = match self.mode {
            Mode::Timestamp => "Type a Unix time (seconds or milliseconds) or a date like 2024-05-17T10:30:00Z. Empty means now.",
            _ => "Type or paste text.",
        };
        v_flex()
            .gap_3()
            .child(tabs)
            .child(div().text_size(ui::kit::tokens::text_ui_sm(cx)).text_color(muted).child(hint))
            .child(Textarea::new(&self.input))
            .child(actions)
            .child(Textarea::new(&self.output))
            .child(div().h(px(18.)).text_size(ui::kit::tokens::text_ui_sm(cx)).text_color(danger).child(self.error.clone().unwrap_or_default()))
    }
}

impl MiraiWindow {
    pub(crate) fn browser_tool_encode(&mut self, _id: u32, window: &mut Window, cx: &mut Context<Self>) {
        let input = cx.new(|cx| TextareaState::new(window, cx).rows(5).placeholder("Input"));
        let output = cx.new(|cx| TextareaState::new(window, cx).rows(5).placeholder("Output"));
        let view = cx.new(|_| EncodeView { mode: Mode::Base64, input, output, error: None });
        window.open_dialog(cx, move |dialog, _, _| dialog.title("Encode / decode, timestamps").w(px(480.)).child(view.clone()).footer(close_footer()));
    }
}
