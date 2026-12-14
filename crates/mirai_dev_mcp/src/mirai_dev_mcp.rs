//! mirai-dev-mcp: a separate MCP server (streamable HTTP, JSON replies only) on 127.0.0.1:10131 that drives the
//! Mirai window like a person: tree, click, hover, type, keys, scroll, screenshot, state, actions.
//! Off by default. Settings → Advanced → "Dev MCP (UI control)" starts and stops it.
//! Not part of mirai-mcp on purpose: that one controls agents, this one controls the screen.

mod driver;
mod screenshot;
mod server;
mod tools;

use gpui_kit::{App, Task};
use std::cell::RefCell;

pub fn url() -> String {
    format!("http://127.0.0.1:{}/mcp", paths::dev_mcp_port())
}

struct Running {
    listener: tokio::task::JoinHandle<()>,
    _bridge: Task<()>,
}

thread_local! {
    static RUNNING: RefCell<Option<Running>> = const { RefCell::new(None) };
}

/// Starts or stops the server and the element recording. Main thread only.
pub fn set_enabled(enabled: bool, cx: &mut App) {
    let running = RUNNING.with(|slot| slot.borrow().is_some());
    if enabled == running {
        return;
    }
    if !enabled {
        ui_probe::set_recording(false);
        if let Some(stopped) = RUNNING.with(|slot| slot.borrow_mut().take()) {
            stopped.listener.abort();
        }
        return;
    }
    ui_probe::set_recording(true);
    let (commands, received) = tokio::sync::mpsc::unbounded_channel();
    let listener = tokio::spawn(async move {
        if let Err(error) = server::serve(commands).await {
            eprintln!("mirai-dev-mcp off: {error:#}");
        }
    });
    let bridge = cx.spawn(async move |cx| driver::run(received, cx).await);
    RUNNING.with(|slot| *slot.borrow_mut() = Some(Running { listener, _bridge: bridge }));
}
