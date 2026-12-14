//! What the tool scripts send back: `{ kind: "tool-copy", text, colour? }`. The text goes on the
//! clipboard; a colour is also remembered for the Tools menu.

use gpui_kit::*;
use serde_json::Value;

use super::recent_colours::{normalise_hex, remember_colour};
use crate::MiraiWindow;
use crate::window_notices::NoticeExt as _;

#[derive(Debug, PartialEq)]
pub(crate) enum ToolMessage {
    Copy { text: String },
    CopyColour { hex: String },
}

pub(crate) fn parse_tool_message(message: &Value) -> Option<ToolMessage> {
    if message.get("kind").and_then(Value::as_str) != Some("tool-copy") {
        return None;
    }
    let text = message.get("text").and_then(Value::as_str)?.to_string();
    if text.is_empty() {
        return None;
    }
    if message.get("colour").and_then(Value::as_bool) == Some(true) {
        return normalise_hex(&text).map(|hex| ToolMessage::CopyColour { hex });
    }
    Some(ToolMessage::Copy { text })
}

impl MiraiWindow {
    pub(crate) fn on_tool_message(&mut self, message: &Value, cx: &mut Context<Self>) {
        let Some(parsed) = parse_tool_message(message) else { return };
        let notice = match parsed {
            ToolMessage::Copy { text } => {
                cx.write_to_clipboard(ClipboardItem::new_string(text));
                "Copied".to_string()
            }
            ToolMessage::CopyColour { hex } => {
                cx.write_to_clipboard(ClipboardItem::new_string(hex.clone()));
                remember_colour(&hex);
                format!("Copied {hex}")
            }
        };
        self.hub.read_notice(notice);
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[::core::prelude::v1::test]
    fn plain_copy_is_parsed() {
        let message = json!({ "kind": "tool-copy", "text": "https://example.com/a.png" });
        assert_eq!(parse_tool_message(&message), Some(ToolMessage::Copy { text: "https://example.com/a.png".into() }));
    }

    #[::core::prelude::v1::test]
    fn colour_copy_is_normalised() {
        let message = json!({ "kind": "tool-copy", "text": "#ABCDEF", "colour": true });
        assert_eq!(parse_tool_message(&message), Some(ToolMessage::CopyColour { hex: "#abcdef".into() }));
    }

    #[::core::prelude::v1::test]
    fn bad_messages_are_ignored() {
        assert_eq!(parse_tool_message(&json!({ "kind": "tool-copy", "text": "" })), None);
        assert_eq!(parse_tool_message(&json!({ "kind": "tool-copy", "text": "red", "colour": true })), None);
        assert_eq!(parse_tool_message(&json!({ "kind": "other", "text": "x" })), None);
    }
}
