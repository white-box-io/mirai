//! Colour picker: a loupe that follows the pointer and reads real pixels from a picture of the page, so
//! images, gradients and video pick right. A click copies the hex (see `tools/messages.rs`).
//!
//! The page script asks for the picture with `{ kind: "tool-colour-capture" }` when it starts and after
//! each scroll; Mirai answers with the viewport as PNG base64. The page's EyeDropper is not used: it only
//! opens on a real click inside the page, so started from the Tools menu it always failed without a word.

use gpui_kit::*;
use serde_json::{Value, json};

use crate::MiraiWindow;

const SCRIPT: &str = include_str!("../../scripts/tools/colour_picker.js");
const PICKER: &str = "window.__miraiTools && window.__miraiTools.colourPicker";

/// Base64 from the DevTools protocol, checked before it goes inside a script.
fn is_base64(data: &str) -> bool {
    !data.is_empty() && data.bytes().all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'+' | b'/' | b'='))
}

/// The script that hands the picture to the picker, or tells it there is none.
fn frame_script(reply: Result<Value, String>) -> String {
    match reply.ok().as_ref().and_then(|reply| reply.get("data")).and_then(Value::as_str) {
        Some(data) if is_base64(data) => format!("{PICKER} && {PICKER}.frame('{data}');"),
        _ => format!("{PICKER} && {PICKER}.failed();"),
    }
}

impl MiraiWindow {
    pub(crate) fn browser_tool_colour_picker(&mut self, id: u32, _window: &mut Window, _cx: &mut Context<Self>) {
        self.run_page_tool(id, SCRIPT, "colourPicker");
    }

    /// The picker wants a picture of what shows now.
    pub(crate) fn on_colour_capture(&mut self, id: u32) {
        let Some(engine) = self.tool_engine(id) else { return };
        let page = engine.clone();
        engine.devtools_call("Page.captureScreenshot", json!({ "format": "png", "fromSurface": true }), move |reply| {
            page.run_script(&frame_script(reply));
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn the_picture_goes_to_the_picker() {
        let script = frame_script(Ok(json!({ "data": "iVBORw0KGgo=" })));
        assert!(script.ends_with(".frame('iVBORw0KGgo=');"));
    }

    #[::core::prelude::v1::test]
    fn anything_but_base64_is_refused() {
        assert!(frame_script(Ok(json!({ "data": "abc');alert(1);('" }))).ends_with(".failed();"));
        assert!(frame_script(Ok(json!({ "data": "" }))).ends_with(".failed();"));
        assert!(frame_script(Ok(json!({}))).ends_with(".failed();"));
        assert!(frame_script(Err("closed".into())).ends_with(".failed();"));
    }
}
