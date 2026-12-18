//! One background thread forwards debug service events into an async channel; the UI applies
//! each drained batch once.

use std::path::PathBuf;
use std::sync::mpsc::RecvTimeoutError;
use std::sync::{Arc, Weak};
use std::time::Duration;

use debug_service::{DebugEvent, DebugService};
use futures::StreamExt as _;
use futures::channel::mpsc::UnboundedSender;
use gpui_kit::*;

use super::actions::await_request;
use super::editor_link;
use super::state::DebuggerStatus;
use crate::MiraiWindow;

struct StoppedInfo {
    thread: i64,
    file: Option<PathBuf>,
    line: Option<u32>,
}

#[derive(Default)]
struct FollowUp {
    stopped: Option<StoppedInfo>,
    refresh_breakpoints: bool,
}

/// `DebugService` owns a single-consumer `std::sync::mpsc::Receiver`, so it is not `Sync`.
/// Only this one thread ever reads events; the UI only sends commands.
/// It holds a weak reference so a project switch drops the service (and its adapter) instead of
/// this thread keeping it alive forever.
struct EventThreadService(Weak<DebugService>);

unsafe impl Send for EventThreadService {}

const EVENT_POLL: Duration = Duration::from_millis(500);

pub(super) fn start(service: Arc<DebugService>, cx: &mut Context<MiraiWindow>) -> Task<()> {
    let (sender, mut receiver) = futures::channel::mpsc::unbounded::<DebugEvent>();
    let thread_service = EventThreadService(Arc::downgrade(&service));
    let service = Arc::downgrade(&service);
    let _ = std::thread::Builder::new()
        .name("debug-events".to_string())
        .spawn(move || forward_events(thread_service, sender));
    cx.spawn(async move |this, cx| {
        while let Some(first) = receiver.next().await {
            let mut batch = vec![first];
            #[allow(deprecated)]
            while let Some(event) = receiver.try_next().ok().flatten() {
                batch.push(event);
            }
            let follow = this.update(cx, |this, cx| {
                let follow = apply_batch(this, batch, cx);
                cx.notify();
                follow
            });
            let Ok(follow) = follow else { break; };
            let Some(service) = service.upgrade() else { break; };
            if let Some(stopped) = follow.stopped {
                if !load_stopped(&this, &service, stopped, cx).await { break; }
            }
            if follow.refresh_breakpoints {
                if !refresh_breakpoints(&this, &service, cx).await { break; }
            }
        }
    })
}

fn forward_events(service: EventThreadService, sender: UnboundedSender<DebugEvent>) {
    loop {
        let Some(live) = service.0.upgrade() else { return; };
        let received = live.recv_timeout(EVENT_POLL);
        drop(live);
        match received {
            Ok(event) => {
                if sender.unbounded_send(event).is_err() { return; }
            }
            Err(RecvTimeoutError::Timeout) => {
                if sender.is_closed() { return; }
            }
            Err(RecvTimeoutError::Disconnected) => return,
        }
    }
}

fn apply_batch(this: &mut MiraiWindow, events: Vec<DebugEvent>, cx: &mut Context<MiraiWindow>) -> FollowUp {
    let mut follow = FollowUp::default();
    for event in events {
        match event {
            DebugEvent::Stopped { thread, file, line, .. } => {
                let thread = thread.or_else(|| this.debugger.threads.first().map(|thread| thread.id)).unwrap_or(0);
                let file = file.map(PathBuf::from);
                this.debugger.status = DebuggerStatus::Paused { thread, file: file.clone(), line };
                follow.stopped = Some(StoppedInfo { thread, file, line });
            }
            DebugEvent::Continued { .. } => {
                this.debugger.status = DebuggerStatus::Running;
                this.debugger.frames.clear();
                this.debugger.scopes.clear();
                this.debugger.variables.clear();
                this.debugger.watch_results.clear();
                this.debugger.selected_frame = None;
                editor_link::clear_paused(this, cx);
            }
            DebugEvent::Output { text, .. } => {
                for line in text.lines() {
                    this.debugger.push_console(line.to_string());
                }
            }
            DebugEvent::Terminated => {
                this.debugger.status = DebuggerStatus::Idle;
                this.debugger.clear_session();
                editor_link::clear_paused(this, cx);
            }
            DebugEvent::BreakpointsVerified(_) => {
                follow.refresh_breakpoints = true;
            }
        }
    }
    follow
}

async fn load_stopped(this: &WeakEntity<MiraiWindow>, service: &Arc<DebugService>, stopped: StoppedInfo, cx: &mut AsyncApp) -> bool {
    let threads = await_request(service.threads()).await;
    let frames = await_request(service.stack_frames(stopped.thread)).await;
    let top_frame = frames.as_ref().ok().and_then(|frames| frames.first()).cloned();
    let top = top_frame.as_ref().map(|frame| frame.id);
    let updated = this.update(cx, |this, cx| {
        match threads {
            Ok(threads) => this.debugger.threads = threads,
            Err(error) => this.debugger.push_console(format!("Debugger: {error}")),
        }
        match frames {
            Ok(frames) => this.debugger.frames = frames,
            Err(error) => this.debugger.push_console(format!("Debugger: {error}")),
        }
        match top {
            Some(top) => this.debug_select_frame(top, cx),
            None => {
                this.debugger.selected_frame = None;
                this.debugger.scopes.clear();
                this.debugger.watch_results.clear();
            }
        }
        cx.notify();
    });
    if updated.is_err() { return false; }
    let file = stopped.file.or_else(|| top_frame.as_ref().and_then(|frame| frame.path().map(PathBuf::from)));
    let line = stopped.line.or_else(|| top_frame.as_ref().map(|frame| frame.line)).filter(|line| *line > 0);
    if let (Some(file), Some(line)) = (file, line) {
        show_paused_in_window(this, file, line, cx);
    }
    true
}

fn show_paused_in_window(this: &WeakEntity<MiraiWindow>, file: PathBuf, line: u32, cx: &mut AsyncApp) {
    // The browser or terminal that hit the breakpoint usually has focus, so prefer this window's
    // own handle over the active window.
    let own = this.update(cx, |this, _| this.debugger.window).ok().flatten();
    let Some(window) = own.or_else(|| cx.update(|app| app.active_window())) else { return; };
    let this = this.clone();
    let _ = cx.update(move |app| {
        let _ = window.update(app, move |_, window, app| {
            let _ = this.update(app, |this, cx| {
                editor_link::show_paused(this, file, line, window, cx);
                cx.notify();
            });
        });
    });
}

async fn refresh_breakpoints(this: &WeakEntity<MiraiWindow>, service: &Arc<DebugService>, cx: &mut AsyncApp) -> bool {
    let listed = await_request(service.breakpoints()).await;
    this.update(cx, |this, cx| {
        match listed {
            Ok(breakpoints) => {
                this.debugger.breakpoints = breakpoints;
                editor_link::sync_breakpoints(this, cx);
            }
            Err(error) => this.debugger.push_console(format!("Debugger: {error}")),
        }
        cx.notify();
    }).is_ok()
}
