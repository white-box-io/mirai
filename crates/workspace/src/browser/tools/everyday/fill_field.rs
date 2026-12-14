//! Types text into the field that has focus in the page (input, textarea or editable area).

use futures::channel::oneshot;
use gpui_kit::*;
use serde_json::Value;

use crate::browser_engine::BrowserEngine;

const FILL_SCRIPT: &str = "(function (text) { let field = document.activeElement; while (field && field.shadowRoot && field.shadowRoot.activeElement) field = field.shadowRoot.activeElement; if (!field) return false; if (field.isContentEditable) { if (!document.execCommand('insertText', false, text)) field.textContent = text; return true; } const tag = field.tagName; if (tag !== 'INPUT' && tag !== 'TEXTAREA') return false; const setter = Object.getOwnPropertyDescriptor(tag === 'INPUT' ? HTMLInputElement.prototype : HTMLTextAreaElement.prototype, 'value').set; setter.call(field, text); field.dispatchEvent(new Event('input', { bubbles: true })); field.dispatchEvent(new Event('change', { bubbles: true })); return true; })";

pub(super) fn fill_script(text: &str) -> String {
    format!("{FILL_SCRIPT}({})", Value::from(text))
}

/// Fills the focused page field, then tells `report` whether a field took the text.
pub(super) fn fill_focused_field<V: 'static>(engine: &BrowserEngine, text: &str, window: &mut Window, cx: &mut Context<V>, report: impl FnOnce(&mut V, bool, &mut Context<V>) + 'static) {
    let (sender, receiver) = oneshot::channel();
    engine.evaluate(&fill_script(text), move |reply| {
        let _ = sender.send(reply.ok().and_then(|value| value.as_bool()).unwrap_or(false));
    });
    cx.spawn_in(window, async move |this, cx| {
        let filled = receiver.await.unwrap_or(false);
        let _ = this.update(cx, |view, cx| report(view, filled, cx));
    })
    .detach();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn the_text_is_passed_as_an_escaped_string() {
        let script = fill_script("a\"b\nc</script>");
        assert!(script.ends_with("(\"a\\\"b\\nc</script>\")"));
    }
}
