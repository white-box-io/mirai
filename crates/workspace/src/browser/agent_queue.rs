//! One agent command at a time per browser tab. Commands for a busy tab wait in a first-in first-out queue,
//! so two agents on one tab never interleave their steps. A command ends when its answer is sent, when the
//! caller gives up, or after `LOCK_LIMIT`. A sleeping or unloaded tab is woken (page loaded again) first.
//! Waiting (`browser_wait`) is the one thing that runs beside others: it only watches the page.

use std::time::{Duration, Instant};

use browser_bridge::{AgentTag, BrowserCommand};
use futures::channel::oneshot;
use futures::future::{Either, select};
use gpui_kit::*;
use serde_json::Value;

use super::agent_requests::{NO_PAGE, Reply};
use super::agent_tabs::tab_label;
use crate::MiraiWindow;
use crate::browser_engine::BrowserEvent;

/// A tab is never locked longer than this by one command (the caller's own limit is shorter).
const LOCK_LIMIT: Duration = Duration::from_secs(120);

pub(crate) struct QueuedCommand {
    pub command: BrowserCommand,
    pub agent: Option<AgentTag>,
    pub reply: Reply,
    /// The tab was just made for this `Open`, which already started loading.
    pub opened: bool,
}

fn runs_beside_others(command: &BrowserCommand) -> bool {
    matches!(command, BrowserCommand::PageCall { function, .. } if function == "waitFor")
}

/// The answer, or None when the caller gave up, the answer never came, or `LOCK_LIMIT` passed.
async fn wait_for_answer(answer: oneshot::Receiver<Result<Value, String>>, reply: &mut Reply, timer: gpui_kit::Task<()>) -> Option<Result<Value, String>> {
    let answered = select(answer, reply.cancellation());
    match select(answered, timer).await {
        Either::Left((Either::Left((Ok(result), _)), _)) => Some(result),
        _ => None,
    }
}

impl MiraiWindow {
    /// Runs the command now, or puts it in the tab's queue when another command is running there.
    pub(crate) fn submit_agent_command(&mut self, id: u32, queued: QueuedCommand, window: &mut Window, cx: &mut Context<Self>) {
        let Some(browser) = self.browsers.get_mut(&id) else {
            let _ = queued.reply.send(Err(NO_PAGE.into()));
            return;
        };
        let holds_lock = !runs_beside_others(&queued.command);
        if holds_lock && browser.agent_busy {
            browser.agent_queue.push_back(queued);
            return;
        }
        self.start_agent_command(id, queued, holds_lock, window, cx);
    }

    fn start_agent_command(&mut self, id: u32, queued: QueuedCommand, holds_lock: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.ensure_browser_started(id, window, cx);
        let Some(browser) = self.browsers.get_mut(&id) else {
            let _ = queued.reply.send(Err(NO_PAGE.into()));
            return;
        };
        browser.agent_active += 1;
        browser.agent_busy |= holds_lock;
        browser.last_agent_use = Some(Instant::now());
        let QueuedCommand { command, agent, reply, opened } = queued;
        let reply = self.release_when_answered(id, reply, holds_lock, cx);
        self.dispatch_agent_command(id, command, agent, reply, opened, window, cx);
    }

    /// A reply that tells the tab, once answered or given up, that its next command may start.
    fn release_when_answered(&self, id: u32, reply: Reply, holds_lock: bool, cx: &mut Context<Self>) -> Reply {
        let Some(events) = self.browsers.get(&id).map(|browser| browser.events.clone()) else { return reply };
        let (guarded, answer) = oneshot::channel();
        let timer = cx.background_executor().timer(LOCK_LIMIT);
        cx.background_executor()
            .spawn(async move {
                let mut reply = reply;
                if let Some(result) = wait_for_answer(answer, &mut reply, timer).await {
                    let _ = reply.send(result);
                }
                let release = BrowserEvent::Run(Box::new(move |this, window, cx| this.release_agent_command(id, holds_lock, window, cx)));
                let _ = events.unbounded_send(release);
            })
            .detach();
        guarded
    }

    pub(crate) fn release_agent_command(&mut self, id: u32, holds_lock: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(browser) = self.browsers.get_mut(&id) else { return };
        browser.agent_active = browser.agent_active.saturating_sub(1);
        if holds_lock {
            browser.agent_busy = false;
        }
        self.start_next_queued_command(id, window, cx);
    }

    fn start_next_queued_command(&mut self, id: u32, window: &mut Window, cx: &mut Context<Self>) {
        loop {
            let Some(browser) = self.browsers.get_mut(&id) else { return };
            if browser.agent_busy {
                return;
            }
            let Some(next) = browser.agent_queue.pop_front() else { return };
            if next.reply.is_canceled() {
                continue;
            }
            self.start_agent_command(id, next, true, window, cx);
            return;
        }
    }

    fn dispatch_agent_command(&mut self, id: u32, command: BrowserCommand, agent: Option<AgentTag>, reply: Reply, opened: bool, window: &mut Window, cx: &mut Context<Self>) {
        if let BrowserCommand::Open { url } = &command {
            if !opened {
                self.browser_navigate_tab(id, crate::browser_urls::normalize_address(url), cx);
            }
            self.ensure_browser_started(id, window, cx);
            if let Some(browser) = self.browsers.get_mut(&id) {
                browser.load_waiters.push(reply);
            }
            return;
        }
        let Some(browser) = self.browsers.get_mut(&id) else {
            let _ = reply.send(Err(NO_PAGE.into()));
            return;
        };
        if browser.suspended {
            browser.suspended = false;
            if let Some(engine) = &browser.engine {
                engine.resume();
            }
        }
        if let Some(engine) = browser.engine.clone() {
            return self.run_command_on_engine(id, engine, command, agent, reply, cx);
        }
        self.wake_tab_then_run(id, command, agent, reply, window, cx);
    }

    /// The tab was unloaded or never drawn: load its page again, then run the command.
    fn wake_tab_then_run(&mut self, id: u32, command: BrowserCommand, agent: Option<AgentTag>, reply: Reply, window: &mut Window, cx: &mut Context<Self>) {
        let Some(browser) = self.browsers.get_mut(&id) else {
            let _ = reply.send(Err(NO_PAGE.into()));
            return;
        };
        if let Some(message) = browser.start_error.clone() {
            let _ = reply.send(Err(message));
            return;
        }
        if browser.pending_url.is_none() {
            let _ = reply.send(Err(format!("{} has no page yet: call browser_open with tab {}", tab_label(id), tab_label(id))));
            return;
        }
        let (loaded, loaded_answer) = oneshot::channel();
        browser.load_waiters.push(loaded);
        self.ensure_browser_engine(id, window, cx);
        cx.spawn_in(window, async move |this, cx| match loaded_answer.await {
            Ok(Ok(_)) => {
                let _ = this.update_in(cx, move |this, window, cx| this.run_after_wake(id, command, agent, reply, window, cx));
            }
            Ok(Err(message)) => {
                let _ = reply.send(Err(format!("{} could not wake up: {message}", tab_label(id))));
            }
            Err(_) => {
                let _ = reply.send(Err(format!("{} was closed while waking up", tab_label(id))));
            }
        })
        .detach();
    }

    fn run_after_wake(&mut self, id: u32, command: BrowserCommand, agent: Option<AgentTag>, reply: Reply, _window: &mut Window, cx: &mut Context<Self>) {
        match self.browsers.get(&id).and_then(|browser| browser.engine.clone()) {
            Some(engine) => self.run_command_on_engine(id, engine, command, agent, reply, cx),
            None => {
                let _ = reply.send(Err(format!("{} went to sleep again: try the command once more", tab_label(id))));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn only_waiting_runs_beside_other_commands() {
        assert!(runs_beside_others(&BrowserCommand::PageCall { function: "waitFor".into(), arguments: Vec::new() }));
        assert!(!runs_beside_others(&BrowserCommand::PageCall { function: "read".into(), arguments: Vec::new() }));
        assert!(!runs_beside_others(&BrowserCommand::Console));
    }
}
