//! Tools that drive Mirai's Browser pane. The pane lives on the UI thread; calls go through `browser_bridge`.
//!
//! - `catalog`: the tool list agents see.
//! - `agents`: each calling thread's cursor name and colour (many agents can work in one page).
//! - this file: turns a tool call into a pane command, plus the waits (element, guide answer).

mod agents;
mod catalog;
mod chatgpt;
mod clone;
mod scan_files;
mod target;
mod wait;

use std::time::Duration;

use anyhow::Result;
use browser_bridge::{AgentTag, BrowserCommand};
use serde_json::{Value, json};

pub use catalog::tool_list;

const REPLY_LIMIT: Duration = Duration::from_secs(30);
const RECORD_STOP_LIMIT: Duration = Duration::from_secs(10 * 60);
const WATCH_DEFAULT: Duration = Duration::from_secs(45);
const WATCH_MAX: Duration = Duration::from_secs(300);
const GUIDE_STEP: Duration = Duration::from_millis(300);

pub fn is_browser_tool(name: &str) -> bool {
    name.starts_with("browser_") || name.starts_with("window_record_")
}

/// `mockup` may be true/false or a style name such as "iphone3d".
fn mockup_of(arguments: &Value) -> String {
    match arguments.get("mockup") {
        Some(Value::String(style)) => style.clone(),
        Some(Value::Bool(true)) => "iphone".into(),
        _ => String::new(),
    }
}

fn page_call(function: &str, arguments: Vec<String>) -> BrowserCommand {
    BrowserCommand::PageCall { function: function.to_string(), arguments }
}

fn text_of(arguments: &Value, key: &str) -> Option<String> {
    arguments.get(key).and_then(Value::as_str).map(String::from)
}

fn number_text(arguments: &Value, key: &str) -> String {
    arguments.get(key).and_then(Value::as_i64).map(|number| number.to_string()).unwrap_or_default()
}

fn flag_of(arguments: &Value, key: &str, default: bool) -> bool {
    arguments.get(key).and_then(Value::as_bool).unwrap_or(default)
}

fn coordinates(value: &Value) -> Option<(f64, f64)> {
    Some((value.get("x")?.as_f64()?, value.get("y")?.as_f64()?))
}

/// `from` is {x,y} or a selector string; `to` is {x,y}.
fn drag_command(arguments: &Value) -> Result<BrowserCommand, String> {
    let to = arguments.get("to").and_then(coordinates).ok_or("to must be {x, y}")?;
    let (from_selector, from) = match arguments.get("from") {
        Some(Value::String(selector)) => (selector.clone(), None),
        Some(value) => (String::new(), Some(coordinates(value).ok_or("from must be {x, y} or a CSS selector")?)),
        None => return Err("from is required: {x, y} or a CSS selector".into()),
    };
    let steps = arguments.get("steps").and_then(Value::as_u64).unwrap_or(0).min(u64::from(u32::MAX)) as u32;
    Ok(BrowserCommand::Drag { from_selector, from, to, steps })
}

fn command_for(name: &str, arguments: &Value) -> Result<BrowserCommand, String> {
    let need = |key: &str| text_of(arguments, key).ok_or_else(|| format!("{key} is required"));
    let optional = |key: &str| text_of(arguments, key).unwrap_or_default();
    match name {
        "browser_open" => Ok(BrowserCommand::Open { url: need("url")? }),
        "browser_click" => {
            let point = coordinates(arguments);
            if optional("selector").is_empty() && point.is_none() {
                return Err("give a selector, a ref, text, or both x and y".into());
            }
            Ok(BrowserCommand::Click { selector: optional("selector"), point })
        }
        "browser_drag" => drag_command(arguments),
        "browser_paste_image" => Ok(BrowserCommand::PasteImage { path: need("path")? }),
        "browser_cdp" => Ok(BrowserCommand::Cdp { method: need("method")?, params: arguments.get("params").cloned().unwrap_or_else(|| json!({})) }),
        "browser_type" => Ok(BrowserCommand::Type { selector: need("selector")?, text: need("text")? }),
        "browser_eval" => Ok(BrowserCommand::Eval { script: need("js")? }),
        "browser_screenshot" => Ok(BrowserCommand::Screenshot { mockup: mockup_of(arguments) }),
        "browser_console" => Ok(BrowserCommand::Console),
        "browser_tabs" => Ok(BrowserCommand::Tabs),
        "browser_read" => Ok(page_call("read", Vec::new())),
        "browser_snapshot" => Ok(page_call("snapshot", Vec::new())),
        "browser_network" => Ok(page_call("network", vec![flag_of(arguments, "clear", false).to_string(), number_text(arguments, "limit")])),
        "browser_press" => Ok(BrowserCommand::Press { key: need("key")?, selector: optional("selector") }),
        "browser_scroll" => Ok(page_call("scroll", vec![optional("selector"), number_text(arguments, "amount")])),
        "browser_select" => Ok(page_call("select", vec![need("selector")?, need("value")?])),
        "browser_hover" => Ok(page_call("hover", vec![need("selector")?])),
        "browser_inspect" => Ok(page_call("inspect", vec![need("selector")?])),
        "browser_navigate" => match need("action")?.as_str() {
            action @ ("back" | "forward" | "reload") => Ok(page_call("navigate", vec![action.to_string()])),
            other => Err(format!("unknown action {other}")),
        },
        "browser_guide" => {
            let steps = arguments.get("steps").filter(|steps| steps.is_array()).map(Value::to_string).unwrap_or_default();
            Ok(page_call("guideSet", vec![steps, optional("mode"), optional("note"), optional("tone")]))
        }
        "browser_guide_clear" => Ok(page_call("guideClear", Vec::new())),
        "browser_tour" => Ok(page_call("tour", vec![optional("until_text"), number_text(arguments, "per_element_ms")])),
        "browser_scan" => Ok(page_call("scan", Vec::new())),
        "browser_say" => {
            let fraction = |key: &str| arguments.get(key).and_then(Value::as_f64).map(|value| value.clamp(0.0, 1.0).to_string()).unwrap_or_default();
            if optional("selector").is_empty() && (fraction("x").is_empty() || fraction("y").is_empty()) {
                return Err("give a selector, or both x and y".into());
            }
            Ok(page_call("say", vec![optional("selector"), fraction("x"), fraction("y"), need("text")?, number_text(arguments, "hold_ms")]))
        }
        "browser_device" => Ok(BrowserCommand::Device { device: need("device")? }),
        "browser_record_start" => Ok(BrowserCommand::RecordStart { fps: arguments.get("fps").and_then(Value::as_u64).unwrap_or(0) as u32, mockup: mockup_of(arguments) }),
        "browser_record_stop" => Ok(BrowserCommand::RecordStop),
        "window_record_start" => Ok(BrowserCommand::WindowRecordStart),
        "window_record_stop" => Ok(BrowserCommand::WindowRecordStop),
        other => Err(format!("unknown tool {other}")),
    }
}

tokio::task_local! {
    /// The `tab` argument of the tool being run; every command it sends aims at that tab.
    static TAB: Option<String>;
}

fn named_tab() -> Option<String> {
    TAB.try_with(|tab| tab.clone()).ok().flatten()
}

async fn send(command: BrowserCommand, agent: Option<AgentTag>, limit: Duration) -> Value {
    match tokio::time::timeout(limit, browser_bridge::call_on(command, agent, named_tab())).await {
        Ok(Ok(value)) => value,
        Ok(Err(error)) => json!({ "error": error }),
        Err(_) => json!({ "error": format!("the browser did not answer in {} seconds", limit.as_secs()) }),
    }
}

/// Events after which the agent should look at the page again.
const NEEDS_SNAPSHOT: [&str; 4] = ["nav", "stuck", "target_missing", "wrong_click"];

/// Waits for the user's next action in the guide; returns every event since the last watch.
async fn watch_guide(timeout: Duration) -> Value {
    let deadline = tokio::time::Instant::now() + timeout;
    loop {
        let mut status = send(page_call("guideEvents", Vec::new()), None, REPLY_LIMIT).await;
        if status.get("error").is_some() {
            // A page that is loading has no guide yet; try again until the time is up.
            if tokio::time::Instant::now() >= deadline {
                return status;
            }
            tokio::time::sleep(GUIDE_STEP).await;
            continue;
        }
        let events = status.get("events").and_then(Value::as_array).cloned().unwrap_or_default();
        if !events.is_empty() {
            let wants_snapshot = events.iter().any(|event| event.get("type").and_then(Value::as_str).is_some_and(|kind| NEEDS_SNAPSHOT.contains(&kind)));
            if wants_snapshot {
                status["snapshot"] = send(page_call("read", Vec::new()), None, REPLY_LIMIT).await;
            }
            return status;
        }
        if tokio::time::Instant::now() >= deadline {
            status["idle"] = json!(true);
            return status;
        }
        tokio::time::sleep(GUIDE_STEP).await;
    }
}

pub async fn run(name: &str, arguments: &Value, caller_thread: Option<&str>) -> Result<Value> {
    let tab = text_of(arguments, "tab").filter(|id| !id.is_empty());
    TAB.scope(tab, run_in_tab(name, arguments, caller_thread)).await
}

async fn run_in_tab(name: &str, arguments: &Value, caller_thread: Option<&str>) -> Result<Value> {
    if name == "browser_guide_watch" {
        let timeout = arguments.get("timeout_ms").and_then(Value::as_u64).map(Duration::from_millis).unwrap_or(WATCH_DEFAULT).min(WATCH_MAX);
        return Ok(watch_guide(timeout).await);
    }
    if name == "browser_ask_ai" {
        return Ok(chatgpt::run(arguments).await);
    }
    if name == "browser_wait" {
        return Ok(wait::run(arguments).await);
    }
    if let Some(answer) = clone::run(name, arguments).await {
        return Ok(answer);
    }
    let resolved_arguments = match target::with_selector(name, arguments).await {
        Ok(resolved) => resolved,
        Err(error) => return Ok(json!({ "error": error })),
    };
    let arguments = &resolved_arguments;
    let command = match command_for(name, arguments) {
        Ok(command) => command,
        Err(error) => return Ok(json!({ "error": error })),
    };
    let agent = agents::tag_for(caller_thread);
    let limit = if name == "browser_record_stop" || name == "window_record_stop" { RECORD_STOP_LIMIT } else { REPLY_LIMIT };
    let mut answer = send(command, agent, limit).await;
    let without_steps = !arguments.get("steps").is_some_and(Value::is_array);
    if name == "browser_guide" && answer.get("error").is_none() && (without_steps || flag_of(arguments, "snapshot", false)) {
        answer["snapshot"] = send(page_call("read", Vec::new()), None, REPLY_LIMIT).await;
    }
    if name == "browser_scan" {
        answer = scan_files::save_kit(&text_of(arguments, "kit_dir").unwrap_or_default(), answer);
    }
    Ok(answer)
}
