//! The browser tools agents see: names, what they do, and their arguments.

use serde_json::{Value, json};

pub(super) fn text(description: &str) -> Value {
    json!({ "type": "string", "description": description })
}

pub(super) fn number(description: &str) -> Value {
    json!({ "type": "integer", "description": description })
}

pub(super) fn flag(description: &str) -> Value {
    json!({ "type": "boolean", "description": description })
}

pub(super) fn tool(name: &str, description: &str, required: &[&str], properties: Value) -> Value {
    json!({ "name": name, "description": description, "inputSchema": { "type": "object", "required": required, "properties": properties } })
}

pub fn tool_list() -> Vec<Value> {
    let mut tools = page_tools();
    tools.push(tabs_tool());
    tools.extend(super::clone::tool_list());
    tools.iter_mut().filter(|tool| tool["name"] != "browser_tabs").for_each(add_tab_argument);
    tools
}

fn tabs_tool() -> Value {
    tool("browser_tabs", "List the Browser pane's tabs: id (\"tab-3\"), title, url, active. Pass an id as `tab` to any browser tool to act on that exact tab.", &[], json!({}))
}

fn add_tab_argument(tool: &mut Value) {
    let description = "Tab id from browser_tabs or an earlier reply, e.g. tab-3. Acts on that tab even when it is not in front. Without it: the tab this thread used last, else the active tab.";
    if let Some(properties) = tool["inputSchema"]["properties"].as_object_mut() {
        properties.insert("tab".to_string(), text(description));
    }
}

fn page_tools() -> Vec<Value> {
    vec![
        // Drive the page
        tool("browser_open", "Open a url in Mirai's Browser pane (shows the pane). A bare localhost:3000 gets http://.", &["url"], json!({ "url": text("Page address") })),
        tool("browser_read", "Read the open page: url, title, visible text and the clickable/typeable elements with a CSS selector for each. Call this before clicking.", &[], json!({})),
        tool(
            "browser_snapshot",
            "One call to see the page: url, title, readable text (capped), links (text + href), forms with their fields, and every interactive element (buttons, links, inputs, selects) with a short `ref` (e12), role, label and visibility. \
Pass a ref to browser_click, browser_type, browser_wait and the other element tools instead of a CSS selector. Refs stay on the elements (data-mirai-ref) until the page navigates.",
            &[],
            json!({}),
        ),
        tool(
            "browser_click",
            "Real mouse click (trusted events, works on canvas apps like Figma) at the centre of an element, or at x, y. Name the element by `ref` (from browser_snapshot), CSS `selector`, or its visible `text`. Your own named cursor glides to the element.",
            &[],
            json!({
                "ref": text("Element ref from browser_snapshot, e.g. e12"),
                "selector": text("CSS selector"),
                "text": text("Visible text or label of the element, e.g. Sign in"),
                "x": number("Viewport pixel from the left, when no element is named"),
                "y": number("Viewport pixel from the top, when no element is named")
            }),
        ),
        tool(
            "browser_drag",
            "Real mouse drag: press at `from`, move in `steps` small moves to `to`, release. Draws shapes and moves things on canvas apps.",
            &["from", "to"],
            json!({
                "from": { "type": ["object", "string"], "description": "{x, y} viewport pixels, or a CSS selector (its centre)", "properties": { "x": { "type": "number" }, "y": { "type": "number" } } },
                "to": { "type": "object", "description": "{x, y} viewport pixels", "required": ["x", "y"], "properties": { "x": { "type": "number" }, "y": { "type": "number" } } },
                "steps": number("Number of moves between press and release, default 12, max 200")
            }),
        ),
        tool(
            "browser_type",
            "Type text into an input, textarea or contenteditable with real input; the old content is replaced. Name the field by `ref` (from browser_snapshot), CSS `selector`, or its visible `label`.",
            &["text"],
            json!({
                "text": text("Text to type"),
                "ref": text("Element ref from browser_snapshot, e.g. e12"),
                "selector": text("CSS selector"),
                "label": text("Visible label or placeholder of the field")
            }),
        ),
        tool(
            "browser_paste_image",
            "Put an image file (PNG, JPG…) on the Windows clipboard, then press a real ctrl+v in the page. Focus the target first (browser_click on the canvas).",
            &["path"],
            json!({ "path": text("Absolute path of the image file") }),
        ),
        tool(
            "browser_cdp",
            "Leader only. Raw Chrome DevTools protocol call on the open page, e.g. Input.dispatchMouseEvent or Emulation.setDeviceMetricsOverride. Returns the protocol result.",
            &["method"],
            json!({ "method": text("Protocol method, e.g. Input.dispatchKeyEvent"), "params": { "type": "object", "description": "Method parameters" } }),
        ),
        tool(
            "browser_ask_ai",
            "Ask a chat AI site (ChatGPT or Gemini, logged in, in Mirai's Browser pane) a question and get its finished answer as text. One question at a time; waits up to 3 minutes. Use it for a second opinion, research or hard questions.",
            &["question"],
            json!({
                "question": text("The full question, with any code or context it needs"),
                "site": { "type": "string", "enum": ["chatgpt", "gemini", "aistudio"], "description": "Which site, default chatgpt. aistudio = Google AI Studio (newest Gemini models)" },
                "new_chat": flag("Start a fresh chat instead of continuing the current one"),
            }),
        ),
        tool(
            "browser_wait",
            "Wait for something on the page (default 10 s, max 60 s; a clear error on timeout). `until` picks what: selector (element visible, also the default when you give a selector or ref), gone (element no longer visible), \
text (text appears), text_gone, url (address contains `url`), load (document.readyState complete; default with no other argument), network_idle (no fetch/XHR running or started for idle_ms).",
            &[],
            json!({
                "until": { "type": "string", "enum": ["selector", "gone", "text", "text_gone", "url", "load", "network_idle"], "description": "What to wait for; inferred from the other arguments when omitted" },
                "selector": text("CSS selector, for until selector or gone"),
                "ref": text("Element ref from browser_snapshot, for until selector or gone"),
                "text": text("Text to wait for, for until text or text_gone"),
                "url": text("Part of the address, for until url"),
                "idle_ms": number("Quiet time for network_idle, default 500"),
                "timeout_ms": number("How long to wait, in milliseconds")
            }),
        ),
        tool("browser_press", "Press a real key or shortcut: f, Enter, Escape, ArrowDown, F5, shift+A, ctrl+d, ctrl+shift+z. Goes to the element matching the selector (focused first), or to the focused element. Tool keys of canvas apps (F, R, T) work.", &["key"], json!({ "key": text("Key or modifier+key, e.g. ctrl+d"), "selector": text("Optional CSS selector") })),
        tool("browser_scroll", "Scroll the element matching the selector into view, or scroll the page down by `amount` pixels (default one screen).", &[], json!({ "selector": text("Optional CSS selector"), "amount": number("Pixels; negative scrolls up") })),
        tool("browser_select", "Choose an option of a <select> by its value or visible text. Name the select by `ref`, `selector` or visible `text`.", &["value"], json!({ "value": text("Option value or text"), "ref": text("Element ref from browser_snapshot"), "selector": text("CSS selector of the select"), "text": text("Visible label of the select") })),
        tool("browser_hover", "Move the pointer over an element (opens hover menus). Name it by `ref`, `selector` or visible `text`.", &[], json!({ "ref": text("Element ref from browser_snapshot"), "selector": text("CSS selector"), "text": text("Visible text of the element") })),
        tool("browser_navigate", "Go back, forward or reload the open page.", &["action"], json!({ "action": { "type": "string", "enum": ["back", "forward", "reload"] } })),
        tool("browser_eval", "Run JavaScript in the open page and return its result as JSON.", &["js"], json!({ "js": text("JavaScript expression or statements") })),
        // Look at it like DevTools
        tool("browser_inspect", "Like DevTools: the element's HTML plus the computed styles (colors, fonts, spacing, radius, shadow, layout) and size of it and up to 60 nodes inside it. Use it to rebuild a component from a reference site.", &["selector"], json!({ "selector": text("CSS selector of the section to inspect") })),
        tool("browser_console", "Recent console errors, warnings, uncaught exceptions and failed requests of the open page.", &[], json!({})),
        tool(
            "browser_network",
            "Recent fetch and XHR requests of the open page (since it loaded): url, method, status (0 = failed), type, durationMs, size in bytes when known, error. Also `pending`, the requests still running.",
            &[],
            json!({ "limit": number("Newest N requests, default 50, max 200"), "clear": flag("Empty the log after reading") }),
        ),
        tool("browser_screenshot", "Screenshot of the open page. Returns the PNG file path. mockup=true puts it inside an iPhone frame (use with browser_device iphone).", &[], json!({ "mockup": flag("Frame the shot in an iPhone") })),
        // Teach
        tool(
            "browser_guide",
            "Coach the user through the page in Mirai's Browser pane. Your cursor goes to the target and the explanation grows out of your name under it. \
THE USER clicks and types; you do not. A step finishes in the page by itself: on reaching expect.url, else when `value` is typed into the target, else when the \
target is clicked, else when a choice is picked, else when the user presses →. Wrong clicks and wrong values get instant hints. The next step shows at once.\n\n\
Call with no steps first to get a `snapshot` of the page (selectors + labels). Then send steps and loop: browser_guide -> browser_guide_watch -> react \
(more steps, or a `note`) -> watch again. Prefer one step at a time on pages you do not know. Keep `say` short and concrete; do not number it.",
            &[],
            json!({
                "steps": {
                    "type": "array",
                    "description": "Steps to show. Omit to start/refresh and get a snapshot.",
                    "items": {
                        "type": "object",
                        "required": ["say"],
                        "properties": {
                            "say": text("What to do, short"),
                            "detail": text("One or two sentences under it"),
                            "target": text("CSS, XPath (leading /) or text=Visible label"),
                            "value": text("Text the user should type (shown with click-to-copy)"),
                            "valueLabel": text("Label above the value"),
                            "fields": { "type": "array", "description": "Several values for a form, each copyable", "items": { "type": "object", "required": ["label", "value"], "properties": { "label": text("Field"), "value": text("Value") } } },
                            "choices": { "type": "array", "items": { "type": "string" }, "description": "Answer chips, first is primary; the pick comes back as an `answer` event" },
                            "notes": { "type": "array", "items": { "type": "object", "required": ["tone", "title"], "properties": { "tone": { "type": "string", "enum": ["good", "bad", "warn", "info"] }, "title": text("Short"), "text": text("Optional") } } },
                            "image": text("'Should look like this' picture: http(s) or data: URL"),
                            "imageCaption": text("Under the picture"),
                            "links": { "type": "array", "items": { "type": "object", "required": ["title", "url"], "properties": { "title": text("Link text"), "url": text("Address"), "newTab": flag("Open in a new tab") } } },
                            "confidence": { "type": "string", "enum": ["high", "low"], "description": "low shows 'page may differ'" },
                            "confidenceNote": text("Text for the low-confidence warning"),
                            "expect": { "type": "object", "properties": { "url": text("The step is done when the address contains this") } }
                        }
                    }
                },
                "mode": { "type": "string", "enum": ["set", "append"], "description": "set replaces the queue (default)" },
                "note": text("A line in the caption, e.g. a correction"),
                "tone": { "type": "string", "enum": ["info", "good", "bad", "warn"] },
                "snapshot": flag("Include a snapshot even when sending steps")
            }),
        ),
        tool(
            "browser_guide_watch",
            "Wait for the user's next action during a guide and return it: step_done, typed, wrong_click, wrong_value, answer, stuck (they pressed ?), closed (esc; the guide stopped), \
target_missing (your target matched nothing for 1.5 s), nav, finished. Returns every event since the last watch and the current step; after nav, stuck, target_missing or \
wrong_click also a fresh snapshot. `idle: true` means nothing happened before the timeout: watch again.",
            &[],
            json!({ "timeout_ms": number("Longest wait, default 45000") }),
        ),
        tool(
            "browser_say",
            "A quick remark the user sees at once: your cursor goes to an element (selector) or a point (x, y = fractions 0–1 of the window, for canvas charts), \
one line hangs under your name and fades after hold_ms. No waiting, no steps: several agents can talk at the same time. Keep text under 12 words.",
            &["text"],
            json!({ "text": text("One short line"), "selector": text("CSS selector to point at"), "x": { "type": "number", "description": "0–1 from the left" }, "y": { "type": "number", "description": "0–1 from the top" }, "hold_ms": number("How long it stays, default 3500") }),
        ),
        tool(
            "browser_tour",
            "Style tour at page speed: scrolls section by section down to the section containing until_text, and in each one points your cursor at a few key \
elements (heading, text, link, image) one after another, each with its CSS (font, size/line-height, weight, colours, radius, padding) for per_element_ms. \
One call does the whole tour; returns every style it showed.",
            &[],
            json!({ "until_text": text("Stop after the section holding this text, e.g. Journal"), "per_element_ms": number("Time per element, default 1100") }),
        ),
        tool(
            "browser_scan",
            "Page sweep at page speed: your cursor visits every visible element (scrolling as it goes), flashes a ring and a tag, pins red markers on problems (low contrast, img without alt, \
button/link without label, tap target under 24px, skipped heading level, empty href) and shows a live counter and a heat map at the end. Returns the issues with selectors plus a design kit: \
tokens (CSS variables text + JSON: colours, type scale, spacing, radii, shadows, borders, transitions) and a component inventory (buttons, inputs, cards, nav links). \
kit_dir writes tokens.css, tokens.json and components.json there.",
            &[],
            json!({ "kit_dir": text("Folder to write tokens.css, tokens.json, components.json into") }),
        ),
        tool("browser_guide_clear","Remove the guide and stop it.", &[], json!({})),
        // Demos
        tool("browser_device", "Show the page as an iPhone (393×852, touch, mobile user agent) or back on desktop. Reloads the page.", &["device"], json!({ "device": { "type": "string", "enum": ["iphone", "desktop"] } })),
        tool("browser_record_start", "Start recording the Browser pane to a video (agent cursors and guides included). mockup=true records it inside an iPhone frame, mockup=\"iphone3d\" in a tilted 3D one.", &[], json!({ "fps": number("Frames per second, default 30, max 30"), "mockup": { "type": ["boolean", "string"], "description": "true or \"iphone\": flat iPhone frame; \"iphone3d\": tilted with glass shine and ground shadow" } })),
        tool("browser_record_stop", "Stop recording; returns the MP4 path (saved in ~/Videos/Mirai).", &[], json!({})),
        tool("window_record_start", "Start recording the whole Mirai window (every pane, GPU-accurate) to an MP4 in ~/Videos/Mirai. Windows main screen only.", &[], json!({})),
        tool("window_record_stop", "Stop the window recording; returns the MP4 path.", &[], json!({})),
    ]
}

#[cfg(test)]
mod tests {
    use super::tool_list;

    #[::core::prelude::v1::test]
    fn every_tool_takes_a_tab_except_the_tab_list() {
        let tools = tool_list();
        assert!(tools.iter().any(|tool| tool["name"] == "browser_tabs"));
        for tool in &tools {
            let has_tab = tool["inputSchema"]["properties"].get("tab").is_some();
            assert_eq!(has_tab, tool["name"] != "browser_tabs", "{}", tool["name"]);
        }
    }
}
