//! Draws the extension quick pick / input box at the top of the window like VS Code's: an optional title, the
//! text field, the prompt or validation message, then the rows. Keys: type to filter, Up / Down, Enter, Escape,
//! Space ticks a row of a many-select pick, Ctrl+V pastes.

use gpui_kit::component::ActiveTheme as _;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::ExtHost;

const WIDTH: Pixels = px(600.);
const MAX_ROWS: usize = 14;

impl ExtHost {
    pub fn render_quick_input(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let input = self.quick.as_mut()?;
        if input.wants_focus {
            input.wants_focus = false;
            window.focus(&input.focus, cx);
        }
        let input = self.quick.as_ref()?;
        let theme = cx.theme().clone();
        let shown_value = if input.password { "•".repeat(input.value.chars().count()) } else { input.value.clone() };
        let field = div()
            .mx_2()
            .mt_2()
            .px_2()
            .py_1()
            .rounded(ui::kit::tokens::radius_sm())
            .border_1()
            .border_color(theme.ring)
            .bg(theme.background)
            .text_size(ui::kit::tokens::text_ui(cx))
            .flex()
            .items_center()
            .child(if shown_value.is_empty() {
                div().text_color(theme.muted_foreground).child(if input.placeholder.is_empty() { " ".to_owned() } else { input.placeholder.clone() })
            } else {
                div().text_color(theme.foreground).child(shown_value)
            })
            .child(div().w(px(1.)).h(px(16.)).bg(theme.foreground));
        let message = input.validation.clone().map(|message| (message, theme.danger)).or_else(|| (!input.prompt.is_empty()).then(|| (input.prompt.clone(), theme.muted_foreground)));
        let active = input.active_handle();
        let mut rows: Vec<AnyElement> = Vec::new();
        for item in input.filtered().into_iter().take(MAX_ROWS * 3) {
            if item.separator {
                rows.push(div().mx_2().mt_1().pt_1().border_t_1().border_color(theme.border).text_size(ui::kit::tokens::text_ui_sm(cx)).text_color(theme.muted_foreground).child(item.label.clone()).into_any_element());
                continue;
            }
            let handle = item.handle;
            let is_active = Some(handle) == active;
            let ticked = input.selected.contains(&handle);
            rows.push(
                div()
                    .id(SharedString::from(format!("ext-quick-row-{handle}")))
                    .mx_1()
                    .px_2()
                    .py_1()
                    .rounded(ui::kit::tokens::radius_sm())
                    .cursor_pointer()
                    .flex()
                    .flex_col()
                    .when(is_active, |row| row.bg(theme.accent))
                    .when(!is_active, |row| row.hover(|row| row.bg(theme.secondary)))
                    .child(
                        div()
                            .flex()
                            .gap_2()
                            .items_center()
                            .text_size(ui::kit::tokens::text_ui(cx))
                            .when(input.can_select_many, |line| line.child(div().w(px(14.)).text_color(theme.ring).child(if ticked { "☑" } else { "☐" })))
                            .child(div().text_color(theme.foreground).child(item.label.clone()))
                            .when(!item.description.is_empty(), |line| line.child(div().text_size(ui::kit::tokens::text_ui_sm(cx)).text_color(theme.muted_foreground).truncate().child(item.description.clone()))),
                    )
                    .when(!item.detail.is_empty(), |row| row.child(div().text_size(ui::kit::tokens::text_ui_sm(cx)).text_color(theme.muted_foreground).truncate().child(item.detail.clone())))
                    .on_click(cx.listener(move |this, _, _, cx| this.quick_accept(Some(handle), cx)))
                    .into_any_element(),
            );
        }
        let empty_pick = input.is_pick && rows.is_empty() && !input.busy;
        let footer = input.can_select_many.then(|| {
            div().px_3().py_1().flex().justify_end().text_size(ui::kit::tokens::text_ui_sm(cx)).text_color(theme.muted_foreground).child(format!("{} selected · Enter to confirm", input.selected.len()))
        });
        let panel = div()
            .id("ext-quick-input")
            .track_focus(&input.focus)
            .w(WIDTH)
            .mt(px(46.))
            .rounded(ui::kit::tokens::radius_md())
            .border_1()
            .border_color(theme.border)
            .bg(theme.popover)
            .shadow_lg()
            .flex()
            .flex_col()
            .pb_1()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, _, cx| this.quick_key(event, cx)))
            .when(!input.title.is_empty(), |panel| panel.child(div().px_3().pt_1p5().text_size(ui::kit::tokens::text_ui_sm(cx)).font_weight(FontWeight::SEMIBOLD).text_color(theme.foreground).child(input.title.clone())))
            .child(field)
            .when(input.busy, |panel| panel.child(div().mx_2().mt_1().h(px(2.)).bg(theme.ring)))
            .when_some(message, |panel, (text, color)| panel.child(div().px_3().pt_1().text_size(ui::kit::tokens::text_ui_sm(cx)).text_color(color).child(text)))
            .when(empty_pick, |panel| panel.child(div().px_3().py_2().text_size(ui::kit::tokens::text_ui(cx)).text_color(theme.muted_foreground).child("No matching results")))
            .when(!rows.is_empty(), |panel| panel.child(div().id("ext-quick-rows").mt_1().max_h(px(26. * MAX_ROWS as f32)).overflow_y_scroll().flex().flex_col().children(rows)))
            .children(footer);
        Some(
            div()
                .id("ext-quick-backdrop")
                .absolute()
                .inset_0()
                .flex()
                .justify_center()
                .items_start()
                .on_mouse_down(MouseButton::Left, cx.listener(|this, _, _, cx| this.hide_quick_input(cx)))
                .child(panel)
                .into_any_element(),
        )
    }

    fn quick_key(&mut self, event: &KeyDownEvent, cx: &mut Context<Self>) {
        let Some(input) = self.quick.as_ref() else { return };
        let keystroke = &event.keystroke;
        let modifiers = &keystroke.modifiers;
        cx.stop_propagation();
        match keystroke.key.as_str() {
            "escape" => self.hide_quick_input(cx),
            "enter" => self.quick_accept(None, cx),
            "up" => self.quick_move(-1, cx),
            "down" => self.quick_move(1, cx),
            "pageup" => self.quick_move(-(MAX_ROWS as isize), cx),
            "pagedown" => self.quick_move(MAX_ROWS as isize, cx),
            "space" if input.can_select_many && !modifiers.control => {
                if let Some(handle) = input.active_handle() {
                    self.quick_toggle(handle, cx);
                }
            }
            "backspace" => {
                let mut value = input.value.clone();
                if modifiers.control {
                    let trimmed = value.trim_end().rfind(char::is_whitespace).map(|at| at + 1).unwrap_or(0);
                    value.truncate(trimmed);
                } else {
                    value.pop();
                }
                self.quick_value_changed(value, cx);
            }
            "v" if modifiers.control => {
                let pasted = cx.read_from_clipboard().and_then(|item| item.text()).unwrap_or_default();
                let value = format!("{}{}", input.value, pasted.lines().next().unwrap_or_default());
                self.quick_value_changed(value, cx);
            }
            "a" if modifiers.control => {}
            _ => {
                if modifiers.control || modifiers.alt || modifiers.platform {
                    return;
                }
                if let Some(typed) = keystroke.key_char.clone().filter(|typed| !typed.chars().any(char::is_control)) {
                    let value = format!("{}{typed}", input.value);
                    self.quick_value_changed(value, cx);
                }
            }
        }
    }
}
