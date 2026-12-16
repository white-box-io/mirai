//! The Files | Git switch above the right-hand panel, and what the git panel asks of the window.

use git_panel::GitPanelEvent;
use gpui_kit::*;
use office::side_by_side::SideRow;

use crate::MiraiWindow;

impl MiraiWindow {
    pub(crate) fn on_git_panel_event(&mut self, event: &GitPanelEvent, window: &mut Window, cx: &mut Context<Self>) {
        match event {
            GitPanelEvent::Notice(message) => {
                self.refresh_git_branch();
                // A commit, pull, push or branch change: the Git tab reads the repository again.
                self.git_graph.update(cx, |graph, cx| graph.mark_stale(cx));
                self.show_git_notice(message.clone(), cx)
            }
            GitPanelEvent::OpenFile(path) => self.open_file(path.clone(), window, cx),
            GitPanelEvent::Committed { pushed } => {
                self.git_graph.update(cx, |graph, cx| graph.mark_stale(cx));
                self.close_drawer(cx);
                if *pushed {
                    self.offer_pull_request(window, cx);
                }
            }
            GitPanelEvent::OpenConflict { top, path } => self.open_conflict_drawer(top.clone(), path.clone(), window, cx),
            GitPanelEvent::ShowDiff { title, rows } => self.show_git_diff(title.clone(), rows.clone(), window, cx),
            GitPanelEvent::ResolveConflicts { folder, files, prompt } => self.start_conflict_task(folder, files, prompt.clone(), cx),
            GitPanelEvent::OpenTerminal { folder } => {
                let name = folder.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
                let folder = folder.to_string_lossy().into_owned();
                self.claude_panel.update(cx, |panel, cx| panel.open_terminal_in(folder, name, window, cx));
            }
            GitPanelEvent::OpenGraph => self.open_git_graph(cx),
        }
    }

    /// The Git tab in the editor area, read fresh each time it opens.
    pub(crate) fn open_git_graph(&mut self, cx: &mut Context<Self>) {
        self.git_graph.update(cx, |graph, cx| graph.mark_stale(cx));
        self.page = crate::Page::Git;
        cx.notify();
    }

    fn start_conflict_task(&mut self, folder: &std::path::Path, files: &[String], prompt: String, cx: &mut Context<Self>) {
        let hub = self.hub.clone();
        let cwd = folder.to_string_lossy().into_owned();
        let owns: Vec<String> = files.iter().map(|file| folder.join(file).to_string_lossy().into_owned()).collect();
        cx.spawn(async move |this, cx| {
            let Ok(answer) = hub.call(hub::HubCall::StartTask { agent_id: "auto".into(), prompt, cwd: Some(cwd), model: None, owns, template: None, parent_thread_id: None }).await else { return };
            match answer.get("threadId").and_then(|id| id.as_str()).map(String::from) {
                Some(thread_id) => {
                    let _ = this.update(cx, |this, cx| this.open_thread(thread_id, cx));
                }
                None => hub.read().notice = Some(answer.get("error").and_then(|error| error.as_str()).unwrap_or("could not start a worker").to_string()),
            }
        })
        .detach();
    }

    fn show_git_notice(&mut self, message: String, cx: &mut Context<Self>) {
        self.hub.read().notice = Some(message);
        cx.notify();
    }

    pub(crate) fn show_git_diff(&mut self, title: String, rows: Vec<SideRow>, window: &mut Window, cx: &mut Context<Self>) {
        self.open_git_diff_tab(title, rows, window, cx);
    }
}
