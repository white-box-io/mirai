//! Password generator: length, character kinds, a new password on every click, Copy and
//! "Fill focused field" (types it into the field the page has focused).

use std::rc::Rc;

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::checkbox::Checkbox;
use gpui_kit::component::{ActiveTheme as _, WindowExt as _, h_flex, v_flex};
use gpui_kit::*;
use rand::rngs::OsRng;

use super::fill_field::fill_focused_field;
use super::password_rules::{MAX_LENGTH, MIN_LENGTH, PasswordOptions, generate_password};
use crate::MiraiWindow;
use crate::browser::tools::dev::close_footer;
use crate::browser_engine::BrowserEngine;

struct PasswordView {
    engine: Rc<BrowserEngine>,
    options: PasswordOptions,
    password: String,
    status: String,
}

impl PasswordView {
    fn new(engine: Rc<BrowserEngine>) -> Self {
        let options = PasswordOptions::default();
        Self { engine, options, password: generate_password(&options, &mut OsRng), status: String::new() }
    }

    fn regenerate(&mut self, cx: &mut Context<Self>) {
        self.password = generate_password(&self.options, &mut OsRng);
        self.status.clear();
        cx.notify();
    }

    fn change_length(&mut self, change: i32, cx: &mut Context<Self>) {
        self.options.length = (self.options.length as i32 + change).clamp(MIN_LENGTH as i32, MAX_LENGTH as i32) as usize;
        self.regenerate(cx);
    }

    fn copy(&mut self, cx: &mut Context<Self>) {
        cx.write_to_clipboard(ClipboardItem::new_string(self.password.clone()));
        self.status = "Copied".to_string();
        cx.notify();
    }

    fn fill(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let password = self.password.clone();
        fill_focused_field(&self.engine, &password, window, cx, |this, filled, cx| {
            this.status = if filled { "Filled the focused field".to_string() } else { "Click a text field in the page first".to_string() };
            cx.notify();
        });
    }

    fn kind_box(&self, id: &'static str, label: &'static str, checked: bool, toggle: fn(&mut PasswordOptions), cx: &mut Context<Self>) -> impl IntoElement {
        h_flex().gap_2().items_center().child(Checkbox::new(id).checked(checked).on_click(cx.listener(move |this, _, _, cx| {
            toggle(&mut this.options);
            this.regenerate(cx);
        }))).child(div().text_size(ui::kit::tokens::text_ui(cx)).child(label))
    }
}

impl Render for PasswordView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let (muted, mono) = (theme.muted_foreground, theme.mono_font_family.clone());
        let options = self.options;
        let length_row = h_flex()
            .gap_2()
            .items_center()
            .child(div().text_size(ui::kit::tokens::text_ui(cx)).child("Length"))
            .child(Button::new("password-shorter").label("-").outline().h(px(28.)).on_click(cx.listener(|this, _, _, cx| this.change_length(-1, cx))))
            .child(div().w(px(32.)).text_center().text_size(ui::kit::tokens::text_ui(cx)).child(options.length.to_string()))
            .child(Button::new("password-longer").label("+").outline().h(px(28.)).on_click(cx.listener(|this, _, _, cx| this.change_length(1, cx))))
            .child(div().text_size(ui::kit::tokens::text_ui_sm(cx)).text_color(muted).child(format!("{MIN_LENGTH} to {MAX_LENGTH}")));
        let kinds = h_flex()
            .gap_4()
            .child(self.kind_box("password-upper", "A-Z", options.upper, |options| options.upper = !options.upper, cx))
            .child(self.kind_box("password-lower", "a-z", options.lower, |options| options.lower = !options.lower, cx))
            .child(self.kind_box("password-digits", "0-9", options.digits, |options| options.digits = !options.digits, cx))
            .child(self.kind_box("password-symbols", "!@#", options.symbols, |options| options.symbols = !options.symbols, cx));
        let output = div().p_3().rounded(ui::kit::tokens::radius_lg()).bg(::theme::palette(cx).field).font_family(mono).text_size(ui::kit::tokens::text_ui_lg(cx)).child(self.password.clone());
        let buttons = h_flex()
            .gap_2()
            .child(Button::new("password-copy").label("Copy").primary().h(px(28.)).on_click(cx.listener(|this, _, _, cx| this.copy(cx))))
            .child(Button::new("password-fill").label("Fill focused field").outline().h(px(28.)).on_click(cx.listener(|this, _, window, cx| this.fill(window, cx))))
            .child(Button::new("password-regenerate").label("Regenerate").outline().h(px(28.)).on_click(cx.listener(|this, _, _, cx| this.regenerate(cx))));
        v_flex().gap_3().child(length_row).child(kinds).child(output).child(buttons).child(div().h(px(18.)).text_size(ui::kit::tokens::text_ui_sm(cx)).text_color(muted).child(self.status.clone()))
    }
}

impl MiraiWindow {
    pub(crate) fn browser_tool_password(&mut self, id: u32, window: &mut Window, cx: &mut Context<Self>) {
        let Some(engine) = self.tool_engine(id) else { return };
        let view = cx.new(|_| PasswordView::new(engine));
        window.open_dialog(cx, move |dialog, _, _| dialog.title("Password generator").w(px(480.)).child(view.clone()).footer(close_footer()));
    }
}
