//! The tool list. Every tool takes a JSON object; element targets are an `id` from ui_tree or `x`,`y` window pixels.

use serde_json::{Value, json};

fn tool(name: &str, description: &str, properties: Value) -> Value {
    json!({ "name": name, "description": description, "inputSchema": { "type": "object", "properties": properties } })
}

pub fn tool_list() -> Vec<Value> {
    let target = json!({ "id": { "type": "string", "description": "Element id from ui_tree" }, "x": { "type": "number" }, "y": { "type": "number" } });
    let with_target = |extra: Value| {
        let mut properties = target.clone();
        properties.as_object_mut().unwrap().extend(extra.as_object().cloned().unwrap_or_default());
        properties
    };
    let modifiers = json!({ "modifiers": { "type": "array", "items": { "type": "string", "enum": ["ctrl", "shift", "alt"] } } });
    vec![
        tool("ui_tree", "Visible elements that registered a probe: id, kind, label, bounds, center, focused, panel. Forces a redraw first.", json!({ "kind": { "type": "string", "description": "Only this kind (button, row, panel, input)" } })),
        tool("ui_click", "Click like a person: mouse move, down, 60 ms, up. button left|right, count 1|2.", with_target(json!({ "button": { "type": "string" }, "count": { "type": "number" }, "modifiers": modifiers["modifiers"] }))),
        tool("ui_hover", "Move the mouse over an element or point.", target.clone()),
        tool("ui_type", "Type text into the focused input.", json!({ "text": { "type": "string" } })),
        tool("ui_key", "Press a key, e.g. ctrl-shift-p, escape, enter, down.", json!({ "key": { "type": "string" } })),
        tool("ui_scroll", "Scroll over an element or point. dy > 0 scrolls down, dx > 0 right (pixels).", with_target(json!({ "dx": { "type": "number" }, "dy": { "type": "number" } }))),
        tool("ui_screenshot", "PNG of the Mirai window written to a file; returns the path.", json!({ "path": { "type": "string", "description": "Output .png path (default: temp folder)" } })),
        tool("ui_state", "Window size, active panel, project, selected thread, open tabs, dialogs, last notices.", json!({})),
        tool("ui_wait", "Wait until an element id appears (or disappears with gone=true). Fails after timeout_ms (default 5000).", json!({ "id": { "type": "string" }, "gone": { "type": "boolean" }, "timeout_ms": { "type": "number" } })),
        tool("ui_actions", "Without name: list action names (filter = substring, available = only those the focus can run). With name: dispatch that action.", json!({ "name": { "type": "string" }, "filter": { "type": "string" }, "available": { "type": "boolean" } })),
    ]
}
