//! Agents drive the Browser pane through mirai-mcp. The server runs on a tokio thread, the pane lives on the
//! UI thread: a request goes through a channel, the UI answers on a one-shot reply.

use std::sync::{Mutex, OnceLock};

use futures::channel::mpsc::{UnboundedReceiver, UnboundedSender, unbounded};
use futures::channel::oneshot;
use serde_json::Value;

pub enum BrowserCommand {
    Open { url: String },
    /// A real mouse click at the element's centre (`selector`) or at `point` (CSS pixels in the viewport).
    Click { selector: String, point: Option<(f64, f64)> },
    /// Press at the start (`from_selector` or `from`), `steps` moves, release at `to`. 0 steps = default.
    Drag { from_selector: String, from: Option<(f64, f64)>, to: (f64, f64), steps: u32 },
    /// A real key press: `f`, `Enter`, `shift+A`, `ctrl+d`. With a selector, that element is focused first.
    Press { key: String, selector: String },
    /// Puts the image file on the Windows clipboard, then presses ctrl+v in the page.
    PasteImage { path: String },
    /// Any DevTools protocol method (leader only).
    Cdp { method: String, params: Value },
    Type { selector: String, text: String },
    Eval { script: String },
    /// Calls `window.__mirai.<function>(...arguments)` in the page (read, exists, press, scroll, select, hover, navigate).
    PageCall { function: String, arguments: Vec<String> },
    /// `mockup`: "" none, "iphone" (or "true") flat iPhone frame, "iphone3d" tilted with shine and shadow.
    Screenshot { mockup: String },
    Console,
    /// "iphone" shows the page at iPhone size (393×852, touch, mobile user agent); "desktop" undoes it.
    Device { device: String },
    RecordStart { fps: u32, mockup: String },
    RecordStop,
    /// Record the whole Mirai window (ffmpeg ddagrab) to ~/Videos/Mirai.
    WindowRecordStart,
    WindowRecordStop,
    /// Every browser tab: id, title, url, active.
    Tabs,
}

/// Who sent a command: their cursor on the page gets this name and an OKLCH pastel of this hue (0–360).
#[derive(Clone)]
pub struct AgentTag {
    pub id: String,
    pub name: String,
    pub hue: u16,
}

pub struct BrowserRequest {
    pub command: BrowserCommand,
    pub agent: Option<AgentTag>,
    /// The tab id ("tab-3") the agent named; None = the thread's last tab, else the active one.
    pub tab: Option<String>,
    pub reply: oneshot::Sender<Result<Value, String>>,
}

struct Channel {
    sender: UnboundedSender<BrowserRequest>,
    receiver: Mutex<Option<UnboundedReceiver<BrowserRequest>>>,
}

fn channel() -> &'static Channel {
    static CHANNEL: OnceLock<Channel> = OnceLock::new();
    CHANNEL.get_or_init(|| {
        let (sender, receiver) = unbounded();
        Channel { sender, receiver: Mutex::new(Some(receiver)) }
    })
}

/// The UI takes the receiving end once, at start.
pub fn take_requests() -> Option<UnboundedReceiver<BrowserRequest>> {
    channel().receiver.lock().ok()?.take()
}

/// Sends one command to the pane and waits for its answer.
pub async fn call(command: BrowserCommand) -> Result<Value, String> {
    call_as(command, None).await
}

/// Like `call`, with the agent's cursor shown on the page.
pub async fn call_as(command: BrowserCommand, agent: Option<AgentTag>) -> Result<Value, String> {
    call_on(command, agent, None).await
}

/// Like `call_as`, aimed at the tab with id `tab` even when it is not in front.
pub async fn call_on(command: BrowserCommand, agent: Option<AgentTag>, tab: Option<String>) -> Result<Value, String> {
    let (reply, answer) = oneshot::channel();
    channel().sender.unbounded_send(BrowserRequest { command, agent, tab, reply }).map_err(|_| "the browser pane is not running".to_string())?;
    answer.await.map_err(|_| "the browser pane dropped the request".to_string())?
}
