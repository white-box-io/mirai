//! Agent input as real (trusted) events through the DevTools protocol: clicks, drags, keys, typing, image paste.
//! Pages such as figma.com ignore synthetic JS events, so the old `window.__mirai` path is only the fallback.

use std::collections::VecDeque;
use std::rc::Rc;

use browser_bridge::AgentTag;
use gpui_kit::*;
use serde_json::{Value, json};

use super::agent_requests::{Reply, agent_prefix, run_page_call};
use super::clipboard;
use super::engine::BrowserEngine;
use super::keys::{Step, key_steps};
use super::pointer::{Point, click_steps, drag_step_count, drag_steps};
use crate::MiraiWindow;

type Finished = Box<dyn FnOnce(Result<(), String>)>;

/// Sends the steps one after another, each after the previous answered, so the page sees them in order.
fn run_steps(engine: Rc<BrowserEngine>, steps: Vec<Step>, done: impl FnOnce(Result<(), String>) + 'static) {
    run_queue(engine, steps.into(), Box::new(done));
}

fn run_queue(engine: Rc<BrowserEngine>, mut queue: VecDeque<Step>, done: Finished) {
    let Some((method, params)) = queue.pop_front() else { return done(Ok(())) };
    let next_engine = engine.clone();
    engine.devtools_call(method, params, move |reply| match reply {
        Ok(_) => run_queue(next_engine, queue, done),
        Err(error) => done(Err(format!("{method}: {error}"))),
    });
}

fn point_of(value: Value) -> Result<Point, String> {
    if let Some(error) = value.get("error").and_then(Value::as_str) {
        return Err(error.to_string());
    }
    match (value.get("x").and_then(Value::as_f64), value.get("y").and_then(Value::as_f64)) {
        (Some(x), Some(y)) => Ok((x, y)),
        _ => Err("the page gave no position for the element".to_string()),
    }
}

/// Scrolls the element into view, shows the agent's cursor, optionally focuses it, and answers with its centre.
/// `mode`: "" only aim, "focus" focus it, "type" focus it and select its content.
fn aim(engine: &BrowserEngine, agent: Option<&AgentTag>, selector: &str, mode: &str, done: impl FnOnce(Result<Point, String>) + 'static) {
    let expression = format!("{}window.__mirai.aim({}, {})", agent_prefix(agent), Value::String(selector.into()), Value::String(mode.into()));
    engine.evaluate(&expression, move |result| done(result.and_then(point_of)));
}

fn locate(engine: &BrowserEngine, agent: Option<&AgentTag>, selector: &str, point: Option<Point>, done: impl FnOnce(Result<Point, String>) + 'static) {
    match point {
        Some(point) if selector.is_empty() => done(Ok(point)),
        _ => aim(engine, agent, selector, "", done),
    }
}

fn reply_with(reply: Reply, answer: Result<Value, String>) {
    let _ = reply.send(answer);
}

pub(crate) fn click(engine: Rc<BrowserEngine>, agent: Option<AgentTag>, selector: String, point: Option<Point>, reply: Reply) {
    let click_engine = engine.clone();
    let aim_agent = agent.clone();
    let aimed_selector = selector.clone();
    locate(&engine, aim_agent.as_ref(), &aimed_selector, point, move |located| match located {
        Err(error) => reply_with(reply, Err(error)),
        Ok((x, y)) => {
            let fallback_engine = click_engine.clone();
            run_steps(click_engine, click_steps((x, y)), move |outcome| match outcome {
                Ok(()) => reply_with(reply, Ok(json!({ "clicked": selector, "x": x, "y": y, "input": "cdp" }))),
                Err(_) if !selector.is_empty() => run_page_call(&fallback_engine, agent.as_ref(), "click", &[selector], reply),
                Err(error) => reply_with(reply, Err(error)),
            });
        }
    });
}

pub(crate) fn drag(engine: Rc<BrowserEngine>, agent: Option<AgentTag>, from_selector: String, from: Option<Point>, to: Point, steps: u32, reply: Reply) {
    let drag_engine = engine.clone();
    locate(&engine, agent.as_ref(), &from_selector, from, move |located| match located {
        Err(error) => reply_with(reply, Err(error)),
        Ok(start) => run_steps(drag_engine, drag_steps(start, to, steps), move |outcome| {
            let answer = outcome.map(|()| json!({ "dragged": true, "from": [start.0, start.1], "to": [to.0, to.1], "steps": drag_step_count(steps), "input": "cdp" }));
            reply_with(reply, answer);
        }),
    });
}

fn send_keys(engine: Rc<BrowserEngine>, agent: Option<AgentTag>, key: String, selector: String, steps: Vec<Step>, reply: Reply) {
    let fallback_engine = engine.clone();
    run_steps(engine, steps, move |outcome| match outcome {
        Ok(()) => reply_with(reply, Ok(json!({ "pressed": key, "input": "cdp" }))),
        Err(_) => run_page_call(&fallback_engine, agent.as_ref(), "press", &[key, selector], reply),
    });
}

pub(crate) fn press(engine: Rc<BrowserEngine>, agent: Option<AgentTag>, key: String, selector: String, reply: Reply) {
    let Ok(steps) = key_steps(&key) else {
        return run_page_call(&engine, agent.as_ref(), "press", &[key, selector], reply);
    };
    if selector.is_empty() {
        return send_keys(engine, agent, key, selector, steps, reply);
    }
    let key_engine = engine.clone();
    let aim_agent = agent.clone();
    let aimed_selector = selector.clone();
    aim(&engine, aim_agent.as_ref(), &aimed_selector, "focus", move |located| match located {
        Err(error) => reply_with(reply, Err(error)),
        Ok(_) => send_keys(key_engine, agent, key, selector, steps, reply),
    });
}

pub(crate) fn type_text(engine: Rc<BrowserEngine>, agent: Option<AgentTag>, selector: String, text: String, reply: Reply) {
    let insert_engine = engine.clone();
    let aim_agent = agent.clone();
    let aimed_selector = selector.clone();
    aim(&engine, aim_agent.as_ref(), &aimed_selector, "type", move |located| match located {
        Err(error) => reply_with(reply, Err(error)),
        Ok(_) => {
            let fallback_engine = insert_engine.clone();
            let insert = vec![("Input.insertText", json!({ "text": text }))];
            run_steps(insert_engine, insert, move |outcome| match outcome {
                Ok(()) => reply_with(reply, Ok(json!({ "typed": selector, "length": text.chars().count(), "input": "cdp" }))),
                Err(_) => run_page_call(&fallback_engine, agent.as_ref(), "type", &[selector, text], reply),
            });
        }
    });
}

/// Image onto the Windows clipboard, then a real ctrl+v in the page (focus the canvas first, e.g. with browser_click).
pub(crate) fn paste_image(engine: Rc<BrowserEngine>, path: String, reply: Reply, cx: &mut Context<MiraiWindow>) {
    let Ok(paste_steps) = key_steps("ctrl+v") else { return reply_with(reply, Err("ctrl+v is not a known key".into())) };
    let copied_path = path.clone();
    cx.spawn(async move |this, cx| {
        let copied = cx.background_executor().spawn(async move { clipboard::copy_image(&copied_path) }).await;
        let _ = this.update(cx, |_, _| match copied {
            Err(error) => reply_with(reply, Err(error)),
            Ok(()) => run_steps(engine, paste_steps, move |outcome| {
                reply_with(reply, outcome.map(|()| json!({ "pasted": path, "method": "windows clipboard + CDP ctrl+v", "input": "cdp" })));
            }),
        });
    })
    .detach();
}

/// The raw escape hatch: any DevTools protocol method.
pub(crate) fn raw_call(engine: &BrowserEngine, method: String, params: Value, reply: Reply) {
    engine.devtools_call(&method, params, move |result| reply_with(reply, result.map(|value| json!({ "result": value }))));
}
