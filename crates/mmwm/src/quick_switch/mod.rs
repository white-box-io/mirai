//! Ctrl+K quick switch: threads, projects and actions that match what you type, over a dimmed window.
//! Up and Down move the highlight, Enter picks it, Escape or a click outside closes it.

mod palette;

use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::*;

use crate::MmwmWindow;
use crate::data::snapshot::Snapshot;
use crate::data::thread_status::RowPhase;
use crate::kit::{Sound, play};
use crate::window::nav::Page;
use crate::window::regions::Region;

const THREADS_SHOWN: usize = 6;
const PROJECTS_SHOWN: usize = 4;

#[derive(Clone, Debug, PartialEq)]
pub enum Entry {
    Thread { id: String, title: String, project: String, provider: String, phase: RowPhase },
    Project { folder: String, name: String, threads: usize },
    /// Starts the draft as a task in the project (Ctrl+Q).
    AddToQueue { folder: String, name: String },
    NewThreadIn { folder: String, name: String },
    NeedsYou,
    OpenIde,
}

pub struct QuickSwitch {
    pub input: Entity<InputState>,
    pub highlight: usize,
    _subscription: Subscription,
}

fn matches(text: &str, query: &str) -> bool {
    query.is_empty() || text.to_lowercase().contains(query)
}

/// What the palette lists for `query`, in its order: threads, projects, actions.
pub fn entries(snapshot: &Snapshot, query: &str, current: (&str, &str)) -> Vec<Entry> {
    let query = query.trim().to_lowercase();
    let mut threads: Vec<_> = snapshot.threads().filter(|row| matches(&row.title, &query)).collect();
    threads.sort_by(|left, right| right.updated_unix.cmp(&left.updated_unix));
    let mut list: Vec<Entry> = threads
        .into_iter()
        .take(THREADS_SHOWN)
        .map(|row| Entry::Thread { id: row.id.clone(), title: row.title.clone(), project: row.project_name.clone(), provider: row.provider.clone(), phase: row.phase })
        .collect();
    let projects: Vec<_> = snapshot.projects.iter().filter(|project| matches(&project.name, &query)).take(PROJECTS_SHOWN).collect();
    list.extend(projects.iter().map(|project| Entry::Project { folder: project.folder.clone(), name: project.name.clone(), threads: project.threads.len() }));
    let (folder, name) = projects.first().map(|project| (project.folder.clone(), project.name.clone())).unwrap_or_else(|| (current.0.to_string(), current.1.to_string()));
    let actions = [
        Entry::AddToQueue { folder: folder.clone(), name: name.clone() },
        Entry::NewThreadIn { folder, name },
        Entry::NeedsYou,
        Entry::OpenIde,
    ];
    // Actions always show: they act on the first matching project, else the one you are in.
    list.extend(actions);
    list
}

pub fn action_label(entry: &Entry) -> String {
    match entry {
        Entry::AddToQueue { name, .. } => format!("Add to queue in {name}"),
        Entry::NewThreadIn { name, .. } => format!("New thread in {name}"),
        Entry::NeedsYou => "Needs you".into(),
        Entry::OpenIde => "Open IDE".into(),
        Entry::Thread { title, .. } => title.clone(),
        Entry::Project { name, .. } => name.clone(),
    }
}

impl MmwmWindow {
    pub(crate) fn toggle_quick_switch(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.quick_switch.is_some() {
            self.close_quick_switch(window, cx);
            return;
        }
        play(Sound::DialogOpen);
        let input = cx.new(|cx| InputState::new(window, cx).placeholder("Search threads, projects and actions"));
        let subscription = cx.subscribe_in(&input, window, |this, _, event: &InputEvent, window, cx| match event {
            InputEvent::PressEnter { .. } => this.pick_highlighted(window, cx),
            InputEvent::Change => {
                if let Some(quick_switch) = &mut this.quick_switch {
                    quick_switch.highlight = 0;
                }
                this.redraw(Region::Frame, cx);
            }
            _ => {}
        });
        input.update(cx, |input, cx| input.focus(window, cx));
        self.quick_switch = Some(QuickSwitch { input, highlight: 0, _subscription: subscription });
        cx.notify();
    }

    pub(crate) fn close_quick_switch(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        play(Sound::PanelClose);
        self.quick_switch = None;
        match self.page() {
            Page::Home | Page::Thread(_) => self.focus_composer(window, cx),
            _ => self.focus_handle.focus(window, cx),
        }
        cx.notify();
    }

    pub(crate) fn quick_switch_entries(&self, cx: &App) -> Vec<Entry> {
        let Some(quick_switch) = &self.quick_switch else { return Vec::new() };
        let query = quick_switch.input.read(cx).value().to_string();
        let folder = self.current_folder();
        let name = crate::data::projects::project_name(&self.hub.read(), &folder);
        entries(&self.snapshot, &query, (&folder, &name))
    }

    pub(crate) fn move_quick_switch(&mut self, down: bool, cx: &mut Context<Self>) {
        let count = self.quick_switch_entries(cx).len();
        let Some(quick_switch) = &mut self.quick_switch else { return };
        if count == 0 {
            return;
        }
        quick_switch.highlight = if down { (quick_switch.highlight + 1) % count } else { (quick_switch.highlight + count - 1) % count };
        cx.stop_propagation();
        self.redraw(Region::Frame, cx);
    }

    fn pick_highlighted(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let highlight = self.quick_switch.as_ref().map(|quick_switch| quick_switch.highlight).unwrap_or(0);
        if let Some(entry) = self.quick_switch_entries(cx).get(highlight).cloned() {
            self.pick_entry(entry, window, cx);
        }
    }

    pub(crate) fn pick_entry(&mut self, entry: Entry, window: &mut Window, cx: &mut Context<Self>) {
        play(Sound::Select);
        self.quick_switch = None;
        match entry {
            Entry::Thread { id, .. } => self.open_thread(id, window, cx),
            Entry::Project { folder, .. } | Entry::NewThreadIn { folder, .. } => self.new_chat(Some(folder), window, cx),
            Entry::AddToQueue { folder, .. } => self.add_draft_to_queue(folder, window, cx),
            Entry::NeedsYou => self.go_to(Page::NeedsYou, window, cx),
            Entry::OpenIde => self.open_ide(cx),
        }
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::projects::{ProjectData, ThreadRowData};

    fn snapshot() -> Snapshot {
        let row = |id: &str, title: &str, updated: u64| ThreadRowData {
            id: id.into(),
            title: title.into(),
            folder: "F:\\mirai".into(),
            project_name: "mirai".into(),
            updated_unix: updated,
            ..ThreadRowData::default()
        };
        Snapshot {
            projects: vec![ProjectData { folder: "F:\\mirai".into(), name: "mirai".into(), folded: false, threads: vec![row("a", "Activity bar redesign", 2), row("b", "Release notes", 1)] }],
            ..Snapshot::default()
        }
    }

    // `gpui_kit::*` brings GPUI's own `test` macro; use the standard one by path.
    #[::core::prelude::v1::test]
    fn query_finds_threads_and_keeps_actions_for_the_project() {
        let list = entries(&snapshot(), "act", ("F:\\mirai", "mirai"));
        assert!(matches!(&list[0], Entry::Thread { id, .. } if id == "a"));
        assert!(!list.iter().any(|entry| matches!(entry, Entry::Thread { id, .. } if id == "b")));
        assert!(list.iter().any(|entry| matches!(entry, Entry::AddToQueue { name, .. } if name == "mirai")));
    }
}
