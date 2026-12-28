//! The "Pull request" section of the thread side panel: the linked PR's checks and review state, a button that
//! sends failed check logs and review comments back to the agent, and "Watch pull request" to link one.

use agent::thread::PrLink;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{Disableable as _, Sizable as _, h_flex, v_flex};
use gpui_kit::*;
use hub::pr_status::PrStatus;

use crate::settings_kit::CONTROL_HEIGHT;
use crate::{MiraiWindow, NoticeExt as _};

const MAX_CHECKS_SHOWN: usize = 6;

/// What the section draws, copied out of the hub so the lock is not held while building elements.
struct PrFacts {
    link: Option<PrLink>,
    status: Option<PrStatus>,
    gathering: bool,
}

fn review_text(decision: Option<&str>) -> Option<&'static str> {
    match decision? {
        "APPROVED" => Some("Approved"),
        "CHANGES_REQUESTED" => Some("Changes requested"),
        "REVIEW_REQUIRED" => Some("Review required"),
        _ => None,
    }
}

fn state_text(state: &str) -> &'static str {
    match state.to_ascii_uppercase().as_str() {
        "MERGED" => "Merged",
        "CLOSED" => "Closed",
        _ => "Open",
    }
}

/// `https://github.com/o/r/pull/42` gives 42.
pub(crate) fn pr_number_from_url(url: &str) -> Option<u64> {
    url.trim_end_matches('/').rsplit('/').next()?.parse().ok()
}

impl MiraiWindow {
    fn pr_facts(&self, thread_id: &str) -> Option<PrFacts> {
        let hub = self.hub.read();
        let thread = hub.thread(thread_id)?;
        Some(PrFacts { link: thread.pr.clone(), status: hub.pr_status(thread_id).cloned(), gathering: hub.pr_fixes_gathering(thread_id) })
    }

    pub(crate) fn render_pr_section(&self, thread_id: &str, cx: &mut Context<Self>) -> Option<Div> {
        let palette = ::theme::palette(cx);
        let facts = self.pr_facts(thread_id)?;
        let title = h_flex().items_center().gap_1().child(div().flex_1().text_size(ui::kit::tokens::text_ui_sm(cx)).text_color(palette.text_muted).child("Pull request"));
        let column = v_flex().gap_1().pb_3().mb_3().border_b_1().border_color(palette.line);
        let Some(link) = facts.link else {
            let watch_thread = thread_id.to_string();
            let button = Button::new("thread-pr-watch")
                .outline()
                .h(CONTROL_HEIGHT)
                .icon(ui::mirai_icon("git-pull-request"))
                .label("Watch pull request")
                .tooltip("Find the pull request for this thread's branch and follow its checks")
                .on_click(cx.listener(move |this, _, window, cx| this.watch_thread_pull_request(watch_thread.clone(), window, cx)));
            return Some(column.child(title.child(button)));
        };
        let url = link.url.clone();
        let open = Button::new("thread-pr-open").ghost().small().icon(ui::mirai_icon("external-link")).tooltip("Open on GitHub").on_click(move |_, window, cx| ui::open_in_mirai(&url, window, cx));
        let mut column = column.child(title.child(open)).child(
            h_flex()
                .gap_2()
                .items_center()
                .text_size(ui::kit::tokens::text_ui(cx))
                .child(ui::mirai_icon("git-pull-request").text_color(palette.text_muted))
                .child(div().font_weight(FontWeight::MEDIUM).text_color(palette.text).child(format!("#{}", link.number)))
                .child(div().flex_1().min_w_0().truncate().text_color(palette.text_muted).child(link.branch.clone())),
        );
        let Some(status) = facts.status else {
            return Some(column.child(div().text_size(ui::kit::tokens::text_ui_sm(cx)).text_color(palette.text_muted).child("Reading checks\u{2026} (only while Mirai has focus)")));
        };
        let mut summary = format!("{} · {} passed", state_text(&status.state), status.passed.len());
        if !status.failed.is_empty() { summary.push_str(&format!(" · {} failed", status.failed.len())); }
        if !status.pending.is_empty() { summary.push_str(&format!(" · {} running", status.pending.len())); }
        if let Some(review) = review_text(status.review_decision.as_deref()) { summary.push_str(&format!(" · {review}")); }
        column = column.child(div().text_size(ui::kit::tokens::text_ui_sm(cx)).text_color(palette.text_muted).child(summary));
        for check in status.failed.iter().take(MAX_CHECKS_SHOWN) {
            column = column.child(
                h_flex()
                    .gap_2()
                    .items_center()
                    .text_size(ui::kit::tokens::text_ui(cx))
                    .child(ui::mirai_icon("close").text_color(palette.red))
                    .child(div().flex_1().min_w_0().truncate().child(check.name.clone())),
            );
        }
        let open_pr = !matches!(status.state.to_ascii_uppercase().as_str(), "MERGED" | "CLOSED");
        let has_work = !status.failed.is_empty() || status.review_decision.as_deref() == Some("CHANGES_REQUESTED");
        if open_pr && has_work {
            let fix_thread = thread_id.to_string();
            column = column.child(
                Button::new("thread-pr-fix")
                    .primary()
                    .h(CONTROL_HEIGHT)
                    .icon(ui::mirai_icon("send"))
                    .label(if facts.gathering { "Reading logs\u{2026}" } else { "Send fixes to agent" })
                    .tooltip("Sends failed check logs and open review comments to this thread")
                    .disabled(facts.gathering)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.hub.send(hub::HubCall::ThreadSendPrFixes { thread_id: fix_thread.clone(), include_checks: true, include_comments: true });
                        cx.notify();
                    })),
            );
        }
        Some(column)
    }

    /// Looks up the PR for the thread's folder off the UI thread, then links it so the hub watches it.
    fn watch_thread_pull_request(&mut self, thread_id: String, window: &mut Window, cx: &mut Context<Self>) {
        let Some(folder) = self.hub.read().thread(&thread_id).map(|thread| thread.cwd.clone()) else { return };
        cx.spawn_in(window, async move |this, cx| {
            let lookup = folder.clone();
            let found = cx.background_executor().spawn(async move { hub::pr_status::pr_for_branch(std::path::Path::new(&lookup)) }).await;
            let _ = this.update(cx, |this, cx| {
                match found {
                    Ok(Some(status)) => {
                        let pr = PrLink { number: status.number, url: status.url, branch: status.branch, folder };
                        this.hub.send(hub::HubCall::ThreadSetPr { thread_id, pr });
                    }
                    Ok(None) => this.hub.read_notice("No pull request for this branch yet".to_string()),
                    Err(problem) => this.hub.read_notice(format!("Pull request: {problem}")),
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// The most recently active thread working in `folder`, so a PR created there can be watched for it.
    pub(crate) fn thread_for_folder(&self, folder: &std::path::Path) -> Option<String> {
        let wanted = normalized(&folder.to_string_lossy());
        let hub = self.hub.read();
        hub.threads.iter().filter(|thread| normalized(&thread.cwd) == wanted).max_by_key(|thread| thread.last_active_at).map(|thread| thread.id.clone())
    }
}

fn normalized(path: &str) -> String {
    path.replace('\\', "/").trim_end_matches('/').to_ascii_lowercase()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn reads_pr_number_and_labels() {
        assert_eq!(pr_number_from_url("https://github.com/o/r/pull/42"), Some(42));
        assert_eq!(pr_number_from_url("https://github.com/o/r/pull/42/"), Some(42));
        assert_eq!(review_text(Some("CHANGES_REQUESTED")), Some("Changes requested"));
        assert_eq!(state_text("merged"), "Merged");
        assert_eq!(normalized("F:\\a\\B\\"), "f:/a/b");
    }
}
