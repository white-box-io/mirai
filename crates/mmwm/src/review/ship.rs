//! Review's git steps, all in the background: commit only this thread's files, push and open a pull request, merge
//! a worktree's branch and remove the worktree.

use std::path::Path;

use agent::thread::PrLink;
use git_panel::thread_ship::{self, RepoFacts};
use gpui_kit::*;
use hub::HubCall;

use super::{ReviewData, same_file};
use crate::MmwmWindow;
use crate::data::shown::ChangeRow;
use crate::kit::{Sound, play};
use crate::window::regions::Region;

const PR_BODY_LIMIT: usize = 3000;

/// The thread's changed files that git still sees as not committed.
pub fn uncommitted_paths(files: &[ChangeRow], facts: &RepoFacts) -> Vec<String> {
    files.iter().filter(|file| facts.uncommitted.iter().any(|path| same_file(path, &file.path))).map(|file| file.path.clone()).collect()
}

/// A pull request makes sense from a branch of its own on a GitHub repo.
pub fn can_open_pr(facts: &RepoFacts) -> bool {
    facts.is_repo && facts.github && !facts.branch.is_empty() && facts.branch != "HEAD" && facts.branch != facts.base
}

impl MmwmWindow {
    /// Runs one git step and shows how it went in the foot.
    fn run_ship_step<Done: Send + 'static>(
        &mut self,
        label: &'static str,
        step: impl FnOnce() -> Result<Done, String> + Send + 'static,
        after: impl FnOnce(&mut Self, Done) -> String + 'static,
        cx: &mut Context<Self>,
    ) {
        if self.review.busy.is_some() {
            return;
        }
        self.review.busy = Some(label);
        self.review.result = None;
        self.redraw(Region::Page, cx);
        cx.spawn(async move |this, cx| {
            let done = cx.background_executor().spawn(async move { step() }).await;
            let _ = this.update(cx, |this, cx| {
                this.review.busy = None;
                this.review.forget_facts();
                play(if done.is_ok() { Sound::Confirm } else { Sound::Error });
                let result = done.map(|done| after(this, done));
                this.review.result = Some(result);
                this.redraw(Region::Page, cx);
            });
        })
        .detach();
    }

    pub(super) fn commit_thread(&mut self, folder: String, title: String, paths: Vec<String>, cx: &mut Context<Self>) {
        let typed = self.review.commit_message.read(cx).value().trim().to_string();
        let message = if typed.is_empty() { title } else { typed };
        let after = |this: &mut Self, done: String| {
            this.review.clear_message = true;
            done
        };
        self.run_ship_step("Committing", move || thread_ship::commit_paths(Path::new(&folder), &paths, &message), after, cx);
    }

    pub(super) fn merge_worktree(&mut self, facts: &RepoFacts, title: String, cx: &mut Context<Self>) {
        let Some(main_folder) = facts.main_folder.clone() else { return };
        let (main_branch, branch) = (facts.main_branch.clone(), facts.branch.clone());
        self.run_ship_step("Merging", move || thread_ship::merge_into_main(Path::new(&main_folder), &main_branch, &branch, &title), |_, done| done, cx);
    }

    /// Removes the worktree; the thread carries on in the main project, and the worktree leaves the project list.
    pub(super) fn remove_worktree(&mut self, thread_id: String, folder: String, facts: &RepoFacts, cx: &mut Context<Self>) {
        let Some(main_folder) = facts.main_folder.clone() else { return };
        let (main, worktree, branch) = (main_folder.clone(), folder.clone(), facts.branch.clone());
        let after = move |this: &mut Self, done: String| {
            this.hub.send(HubCall::ThreadSetCwd { thread_id, cwd: hub::windows_folder(&main_folder) });
            this.hub.send(HubCall::Project(hub::ProjectCall::Remove { folder }));
            done
        };
        self.run_ship_step("Removing", move || thread_ship::remove_worktree(Path::new(&main), Path::new(&worktree), &branch), after, cx);
    }

    pub(super) fn open_pr(&mut self, data: &ReviewData, facts: &RepoFacts, cx: &mut Context<Self>) {
        let (thread_id, folder, title) = (data.thread_id.clone(), data.folder.clone(), data.title.clone());
        let body: String = data.last_answer.chars().take(PR_BODY_LIMIT).collect();
        let (push_folder, branch, facts) = (folder.clone(), facts.branch.clone(), facts.clone());
        let step = move || {
            let top = Path::new(&push_folder);
            git_panel::git_assist::gh_ready()?;
            thread_ship::push(top, &facts.branch, facts.has_upstream)?;
            git_panel::git_assist::create_pull_request(top, &facts.base, &title, &body, false)
        };
        let after = move |this: &mut Self, url: String| {
            let number = thread_ship::pr_number(&url).unwrap_or(0);
            this.hub.send(HubCall::ThreadSetPr { thread_id, pr: PrLink { number, url, branch, folder } });
            format!("Pull request {number} opened")
        };
        self.run_ship_step("Pushing", step, after, cx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(path: &str) -> ChangeRow {
        ChangeRow { path: path.into(), file_name: path.into(), added: 1, removed: 0 }
    }

    #[::core::prelude::v1::test]
    fn only_the_threads_own_uncommitted_files_are_committed() {
        let facts = RepoFacts { is_repo: true, uncommitted: vec!["crates/mmwm/src/a.rs".into(), "other.rs".into()], ..Default::default() };
        assert_eq!(uncommitted_paths(&[file("src/a.rs"), file("src/b.rs")], &facts), vec!["src/a.rs".to_string()]);
    }

    #[::core::prelude::v1::test]
    fn no_pull_request_from_the_base_branch() {
        let facts = RepoFacts { is_repo: true, github: true, branch: "main".into(), base: "main".into(), ..Default::default() };
        assert!(!can_open_pr(&facts));
        assert!(can_open_pr(&RepoFacts { branch: "fix-tabs".into(), ..facts }));
    }
}
