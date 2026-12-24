//! A thread's pull request: failed checks with their logs and the comments, read from GitHub when the page opens.
//! You tick what matters, add a word, and send it to the thread. Nothing is pushed from here.

mod items;
mod page;

pub use items::PullRequestState;

use std::path::Path;

use gpui_kit::*;
use hub::HubCall;
use hub::pr_status;

use crate::MmwmWindow;
use crate::kit::{Sound, play};
use crate::window::regions::Region;
use items::{Feedback, fix_message};

/// Reads the pull request, the logs of its failed checks and its comments. Blocking.
fn read_feedback(folder: &str, number: u64) -> Result<Feedback, String> {
    let top = Path::new(folder);
    let status = pr_status::pr_for_branch(top)?.ok_or("No pull request for this branch")?;
    let logs = status.failed.iter().map(|check| match &check.run_id {
        Some(run_id) => pr_status::failed_check_logs(top, run_id).unwrap_or_else(|problem| format!("Could not read the log: {problem}")),
        None => "GitHub keeps no log for this check.".to_string(),
    });
    let failed = status.failed.iter().map(|check| check.name.clone()).zip(logs).collect();
    let comments = pr_status::review_comments(top, number)?;
    Ok(Feedback { number, url: status.url, failed, comments, passed: status.passed.into_iter().map(|check| check.name).collect(), pending: status.pending.len() })
}

impl MmwmWindow {
    pub(crate) fn load_pull_request(&mut self, cx: &mut Context<Self>) {
        let link = self.page().thread_id().and_then(|thread_id| self.hub.read().thread(thread_id).and_then(|thread| thread.pr.clone()));
        let Some(link) = link else { return };
        let wanted = self.pull_request.start_loading();
        self.redraw(Region::Page, cx);
        cx.spawn(async move |this, cx| {
            let read = cx.background_executor().spawn(async move { read_feedback(&link.folder, link.number) }).await;
            let _ = this.update(cx, |this, cx| {
                if this.pull_request.finish_loading(wanted, read) {
                    this.redraw(Region::Page, cx);
                }
            });
        })
        .detach();
    }

    fn send_feedback(&mut self, thread_id: String, window: &mut Window, cx: &mut Context<Self>) {
        let Some(feedback) = &self.pull_request.feedback else { return };
        let word = self.pull_request.word.read(cx).value().trim().to_string();
        let Some(prompt) = fix_message(feedback, &self.pull_request.picked, &word) else { return };
        play(Sound::Sent);
        self.hub.send(HubCall::SendMessage { thread_id: thread_id.clone(), prompt });
        self.pull_request.word.update(cx, |input, cx| input.set_value("", window, cx));
        self.open_thread(thread_id, window, cx);
    }
}
