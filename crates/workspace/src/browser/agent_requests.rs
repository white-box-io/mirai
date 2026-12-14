//! Commands agents send to the Browser pane through mirai-mcp (`browser_bridge`). Each command that touches
//! the page first tells `presence.js` who sent it, so every agent gets its own cursor.

use browser_bridge::{AgentTag, BrowserCommand, BrowserRequest};
use futures::channel::oneshot;
use gpui_kit::*;
use serde_json::{Value, json};

use std::rc::Rc;

use super::agent_queue::QueuedCommand;
use super::input;
use super::pane::temp_image_path;
use super::screenshots::cap_longest_side;
use super::studio::{device, mockup, recorder};
use crate::MiraiWindow;
use crate::browser_engine::BrowserEngine;
use crate::browser_urls::normalize_address;

pub(crate) type Reply = oneshot::Sender<Result<Value, String>>;

pub(crate) const NO_PAGE: &str = "the Browser pane has no page yet: call browser_open first";

impl MiraiWindow {
    pub(crate) fn on_browser_request(&mut self, request: BrowserRequest, window: &mut Window, cx: &mut Context<Self>) {
        let BrowserRequest { command, agent, tab, reply } = request;
        if reply.is_canceled() {
            return; // the caller already timed out: do not run it later
        }
        match command {
            BrowserCommand::RecordStop => return recorder::stop(reply),
            BrowserCommand::WindowRecordStart => return drop(reply.send(self.start_window_recording(window, cx))),
            BrowserCommand::WindowRecordStop => return self.stop_window_recording(move |result| drop(reply.send(result)), cx),
            BrowserCommand::Tabs => return drop(reply.send(Ok(self.browser_tab_list()))),
            _ => {}
        }
        let target = match self.resolve_agent_tab(tab.as_deref(), agent.as_ref()) {
            Ok(target) => target,
            Err(message) => return drop(reply.send(Err(message))),
        };
        if !matches!(command, BrowserCommand::Open { .. }) && self.agent_target_is_users_tab(target) {
            return drop(reply.send(Err("agents have no tab of their own yet (the user's logins stay private): call browser_open first".into())));
        }
        let (id, opened) = match (&command, target) {
            (BrowserCommand::Open { url }, target) if self.agent_open_needs_own_tab(target) => (self.open_agent_tab(normalize_address(url), cx), true),
            (BrowserCommand::Open { url }, None) => (self.browser_navigate(normalize_address(url), cx), true),
            (_, Some(id)) => (id, false),
            (_, None) => return drop(reply.send(Err(NO_PAGE.into()))),
        };
        self.remember_agent_tab(agent.as_ref(), id);
        let reply = self.reply_with_tab(id, reply, cx);
        self.submit_agent_command(id, QueuedCommand { command, agent, reply, opened }, window, cx);
    }

    /// Runs one command on the tab's page. The tab is awake and the command has its turn.
    pub(crate) fn run_command_on_engine(&mut self, id: u32, engine: Rc<BrowserEngine>, command: BrowserCommand, agent: Option<AgentTag>, reply: Reply, cx: &mut Context<Self>) {
        match command {
            BrowserCommand::Open { .. } | BrowserCommand::RecordStop | BrowserCommand::WindowRecordStart | BrowserCommand::WindowRecordStop | BrowserCommand::Tabs => {}
            BrowserCommand::Click { selector, point } => input::click(engine, agent, selector, point, reply),
            BrowserCommand::Drag { from_selector, from, to, steps } => input::drag(engine, agent, from_selector, from, to, steps, reply),
            BrowserCommand::Press { key, selector } => input::press(engine, agent, key, selector, reply),
            BrowserCommand::Type { selector, text } => input::type_text(engine, agent, selector, text, reply),
            BrowserCommand::PasteImage { path } => input::paste_image(engine, path, reply, cx),
            BrowserCommand::Cdp { method, params } => input::raw_call(&engine, method, params, reply),
            BrowserCommand::PageCall { function, arguments } => run_page_call(&engine, agent.as_ref(), &function, &arguments, reply),
            BrowserCommand::Eval { script } => engine.evaluate(&script, move |result| {
                let _ = reply.send(result.map(|value| json!({ "result": value })));
            }),
            BrowserCommand::Screenshot { mockup } => save_screenshot(&engine, mockup, reply),
            BrowserCommand::Console => {
                let Some(browser) = self.browsers.get(&id) else { return drop(reply.send(Err(NO_PAGE.into()))) };
                let errors: Vec<Value> = browser.errors.iter().rev().take(30).map(|error| json!({ "source": error.source, "text": error.text })).collect();
                let _ = reply.send(Ok(json!({ "url": browser.url, "errors": errors })));
            }
            BrowserCommand::Device { device: name } => {
                let answer = match device::parse(&name) {
                    Some(chosen) => {
                        device::apply(&engine, &chosen);
                        Ok(json!({ "device": name, "reloaded": true }))
                    }
                    None => Err(format!("unknown device {name}: use iphone or desktop")),
                };
                let _ = reply.send(answer);
            }
            BrowserCommand::RecordStart { fps, mockup } => {
                let _ = reply.send(mockup::parse_style(&mockup).and_then(|style| recorder::start(engine, fps, style, cx)));
            }
        }
    }
}

/// Saves a page shot (inside the iPhone frame when `mockup` names a style) and answers with its path.
fn save_screenshot(engine: &BrowserEngine, mockup: String, reply: Reply) {
    let style = match mockup::parse_style(&mockup) {
        Ok(style) => style,
        Err(error) => return drop(reply.send(Err(error))),
    };
    engine.screenshot(None, move |png| {
        std::thread::spawn(move || {
            let saved = png.and_then(|bytes| {
                let bytes = match style {
                    Some(style) => mockup::frame_png(&bytes, mockup::Backdrop::Clear, style)?,
                    None => bytes,
                };
                let bytes = cap_longest_side(bytes)?;
                let path = temp_image_path(if style.is_some() { "mockup" } else { "shot" });
                std::fs::write(&path, bytes).map_err(|error| error.to_string())?;
                Ok(json!({ "path": path.display().to_string() }))
            });
            let _ = reply.send(saved);
        });
    });
}

/// Script that tells `presence.js` whose cursor the next command moves.
pub(crate) fn agent_prefix(agent: Option<&AgentTag>) -> String {
    agent.map(|agent| format!("window.__miraiPresence && window.__miraiPresence.setAgent({}); ", json!({ "id": agent.id, "name": agent.name, "hue": agent.hue }))).unwrap_or_default()
}

/// Calls `window.__mirai.<function>(...strings)` in the page, as `agent` when given, and answers with its value.
pub(crate) fn run_page_call(engine: &BrowserEngine, agent: Option<&AgentTag>, function: &str, arguments: &[String], reply: Reply) {
    let quoted: Vec<String> = arguments.iter().map(|argument| Value::String(argument.clone()).to_string()).collect();
    let expression = format!("{}window.__mirai.{function}({})", agent_prefix(agent), quoted.join(", "));
    engine.evaluate(&expression, move |result| {
        let answer = match result {
            Ok(value) if value.get("error").is_some() => Err(value["error"].as_str().unwrap_or("failed").to_string()),
            other => other,
        };
        let _ = reply.send(answer);
    });
}
