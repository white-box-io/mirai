//! The status bar's encoding: a click asks whether to reopen or save the shown file, then which encoding, as in
//! VS Code.

use gpui_kit::component::command::{Command, CommandItem, CommandState};
use gpui_kit::component::{ActiveTheme as _, WindowExt as _, h_flex};
use gpui_kit::*;
use gpui_kit::prelude::FluentBuilder as _;

use editor_pane::{EncodingChoice, encoding_choices};

use crate::MiraiWindow;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Action {
    Reopen,
    Save,
}

impl Action {
    fn label(self) -> &'static str {
        match self {
            Action::Reopen => "Reopen with encoding",
            Action::Save => "Save with encoding",
        }
    }
}

/// The encodings an action offers, those matching the query first in VS Code's order; the current one leads.
fn choices_for(action: Action, current: Option<&str>, query: &str) -> Vec<EncodingChoice> {
    let query = query.trim().to_lowercase();
    let mut choices: Vec<EncodingChoice> = encoding_choices()
        .into_iter()
        .filter(|choice| action == Action::Save || !choice.save_only)
        .filter(|choice| query.is_empty() || choice.label.to_lowercase().contains(&query) || choice.id.contains(&query))
        .collect();
    choices.sort_by_key(|choice| Some(choice.id) != current);
    choices
}

type Pick = std::rc::Rc<dyn Fn(Action, &'static str, &mut Window, &mut App)>;

pub struct EncodingPicker {
    state: Entity<CommandState>,
    action: Option<Action>,
    current: Option<&'static str>,
    query: String,
    pick: Pick,
}

impl EncodingPicker {
    fn new(current: Option<&'static str>, pick: Pick, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let state = cx.new(|cx| CommandState::new(window, cx));
        Self { state, action: None, current, query: String::new(), pick }
    }

    fn rows(&self) -> Vec<Row> {
        match self.action {
            None => [Action::Reopen, Action::Save].into_iter().filter(|action| action.label().to_lowercase().contains(&self.query.trim().to_lowercase())).map(Row::Action).collect(),
            Some(action) => choices_for(action, self.current, &self.query).into_iter().map(Row::Encoding).collect(),
        }
    }

    fn choose(&mut self, row: usize, window: &mut Window, cx: &mut Context<Self>) {
        match self.rows().get(row).copied() {
            Some(Row::Action(action)) => {
                self.action = Some(action);
                self.query.clear();
                self.state.update(cx, |state, cx| state.set_query(String::new(), window, cx));
                cx.notify();
            }
            Some(Row::Encoding(choice)) => {
                let (pick, action) = (self.pick.clone(), self.action.unwrap_or(Action::Reopen));
                window.close_dialog(cx);
                pick(action, choice.id, window, cx);
            }
            None => {}
        }
    }
}

#[derive(Clone, Copy)]
enum Row {
    Action(Action),
    Encoding(EncodingChoice),
}

impl Render for EncodingPicker {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let picker = cx.weak_entity();
        let confirm = picker.clone();
        let current = self.current;
        let muted = cx.theme().muted_foreground;
        let items: Vec<CommandItem> = self
            .rows()
            .into_iter()
            .map(|row| {
                CommandItem::new().child(move |_, _| match row {
                    Row::Action(action) => div().flex_1().child(action.label()).into_any_element(),
                    Row::Encoding(choice) => h_flex()
                        .flex_1()
                        .gap_2()
                        .child(div().flex_1().child(choice.label))
                        .when(Some(choice.id) == current, |row| row.child(div().text_xs().text_color(muted).child("current")))
                        .into_any_element(),
                })
            })
            .collect();
        let placeholder = match self.action {
            None => "Select an action",
            Some(Action::Reopen) => "Reopen the file with encoding…",
            Some(Action::Save) => "Save the file with encoding…",
        };
        div().capture_key_down(|event: &KeyDownEvent, window: &mut Window, cx: &mut App| {
            if event.keystroke.key == "escape" {
                window.close_dialog(cx);
                cx.stop_propagation();
            }
        }).child(
            Command::new(&self.state)
                .bordered(false)
                .rounded(cx.theme().radius_lg)
                .filterable(false)
                .placeholder(placeholder)
                .max_h(px(360.))
                .items(items)
                .on_query(move |query, _, cx| {
                    let _ = picker.update(cx, |picker, cx| {
                        picker.query = query.to_string();
                        cx.notify();
                    });
                })
                .on_confirm(move |index, window, cx| {
                    let _ = confirm.update(cx, |picker, cx| picker.choose(index.row, window, cx));
                }),
        )
    }
}

impl MiraiWindow {
    pub(crate) fn open_encoding_picker(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let current = self.editor_pane.read(cx).active_encoding_id();
        if current.is_none() {
            return;
        }
        let mirai = cx.entity().downgrade();
        let pick: Pick = std::rc::Rc::new(move |action, id, window, cx| {
            let _ = mirai.update(cx, |this, cx| {
                let result = this.editor_pane.update(cx, |pane, cx| match action {
                    Action::Reopen => pane.reopen_with_encoding(id, window, cx),
                    Action::Save => pane.save_with_encoding(id, window, cx).map(|_| ()),
                });
                if let Err(message) = result {
                    window.push_notification(message, cx);
                }
                cx.notify();
            });
        });
        let picker = cx.new(|cx| EncodingPicker::new(current, pick, window, cx));
        let focus = picker.read(cx).state.read(cx).focus_handle(cx);
        window.defer(cx, move |window, cx| focus.focus(window, cx));
        window.open_dialog(cx, move |dialog, _, _| {
            let picker = picker.clone();
            dialog.close_button(false).p_0().content(move |content, _, _| content.child(picker.clone()))
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn reopening_leaves_out_save_only_encodings_and_the_current_leads() {
        let reopen = choices_for(Action::Reopen, Some("shiftjis"), "");
        assert_eq!(reopen[0].id, "shiftjis");
        assert!(reopen.iter().all(|choice| choice.id != "utf8bom"));
        assert!(choices_for(Action::Save, None, "").iter().any(|choice| choice.id == "utf8bom"));
        assert!(choices_for(Action::Reopen, None, "cyrillic").iter().all(|choice| choice.label.to_lowercase().contains("cyrillic")));
    }
}
