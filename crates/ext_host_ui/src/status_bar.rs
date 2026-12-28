//! mainThreadStatusBar.ts: items extensions put in the status bar. The window draws them on its status bar; a click
//! runs the item's command.

use std::collections::BTreeMap;

use gpui_kit::component::ActiveTheme as _;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use serde_json::Value;
use vscode_exthost::main_thread::UiRequest;
use vscode_exthost::supervisor::State;

use crate::{ExtHost, ExtHostEvent, HostStatus};

/// What is wrong with the host, for the window's status bar. Nothing while it runs or is off on purpose.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HostTrouble {
    Restarting { attempt: u32 },
    Failed { error: String },
}

#[derive(Debug, Clone)]
pub struct StatusItem {
    pub id: String,
    /// Text without `$(icon)` names.
    pub text: String,
    pub tooltip: String,
    /// `ICommandDto`: `{ id, arguments }`.
    pub command: Option<Value>,
    pub align_left: bool,
    pub priority: f64,
}

#[derive(Default)]
pub(crate) struct StatusBar {
    items: BTreeMap<String, StatusItem>,
}

impl StatusBar {
    pub fn clear(&mut self) {
        self.items.clear();
    }

    /// Left items then right items, each by priority (higher first), as VS Code orders them.
    pub fn sorted(&self) -> Vec<StatusItem> {
        let mut items: Vec<StatusItem> = self.items.values().cloned().collect();
        items.sort_by(|a, b| b.align_left.cmp(&a.align_left).then(b.priority.partial_cmp(&a.priority).unwrap_or(std::cmp::Ordering::Equal)));
        items
    }
}

/// `$(sparkle) Claude` reads `Claude`.
pub fn strip_icons(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(start) = rest.find("$(") {
        out.push_str(&rest[..start]);
        match rest[start..].find(')') {
            Some(end) => rest = &rest[start + end + 1..],
            None => {
                rest = "";
            }
        }
    }
    out.push_str(rest);
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn tooltip_text(value: &Value) -> String {
    value.as_str().or(value["value"].as_str()).unwrap_or_default().to_owned()
}

impl ExtHost {
    pub fn host_trouble(&self) -> Option<HostTrouble> {
        if self.status == HostStatus::Starting {
            return None;
        }
        match self.linked.as_ref()?.state() {
            State::Restarting { attempt } => Some(HostTrouble::Restarting { attempt }),
            State::Failed { error } => Some(HostTrouble::Failed { error }),
            _ => None,
        }
    }

    pub(crate) fn handle_status_bar_request(&mut self, request: UiRequest, cx: &mut Context<Self>) {
        match request.method.as_str() {
            "$setEntry" => {
                let id = request.str(0);
                let item = StatusItem {
                    id: id.clone(),
                    text: strip_icons(&request.str(4)),
                    tooltip: tooltip_text(&request.json(5)),
                    command: Some(request.json(7)).filter(|command| command.is_object()),
                    align_left: request.json(10).as_bool().unwrap_or(false),
                    priority: request.json(11).as_f64().unwrap_or(0.),
                };
                self.status_bar.items.insert(id, item);
            }
            "$disposeEntry" => {
                self.status_bar.items.remove(&request.str(0));
            }
            _ => {}
        }
        self.reply(request.req, Value::Null);
        cx.emit(ExtHostEvent::Changed);
        cx.notify();
    }

    /// The items for the window's status bar.
    pub fn status_items(&self) -> Vec<StatusItem> {
        self.status_bar.sorted()
    }

    /// The extension items as one row of small buttons.
    pub fn render_status_items(&self, cx: &mut Context<Self>) -> AnyElement {
        let muted = cx.theme().muted_foreground;
        let items = self.status_items().into_iter().filter(|item| !item.text.is_empty()).map(|item| {
            let command = item.command.clone();
            div()
                .id(SharedString::from(format!("ext-status-{}", item.id)))
                .px_1p5()
                .h_full()
                .flex()
                .items_center()
                .text_size(ui::kit::tokens::text_ui_sm(cx))
                .text_color(muted)
                .when(command.is_some(), |row| row.cursor_pointer().hover(|row| row.bg(ui::kit::tokens::row_hover(cx))))
                .child(item.text.clone())
                .on_click(cx.listener(move |this, _, _, cx| {
                    if let Some(command) = &command {
                        this.run_command_dto(command, cx);
                    }
                }))
        });
        h_flex_row().children(items).into_any_element()
    }
}

fn h_flex_row() -> Div {
    div().flex().flex_row().items_center().h_full().gap_0p5()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn icons_are_dropped() {
        assert_eq!(strip_icons("$(sparkle) Claude"), "Claude");
        assert_eq!(strip_icons("A $(x) B"), "A B");
        assert_eq!(strip_icons("$(sync~spin)"), "");
    }
}
