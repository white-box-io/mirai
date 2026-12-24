//! Left sidebar, like Zed's project panel: search, then each project with its threads.

use agent::thread::ThreadState;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::menu::{ContextMenuExt as _, DropdownMenu as _, PopupMenuItem};
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::{ActiveTheme as _, WindowExt as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use hub::{HubCall, ProjectCall};

use ui_probe::ProbeExt as _;

use ui::synara;

use crate::{MiraiWindow, muted_row};

/// One project heading and its threads, copied out of the hub for drawing.
struct ProjectRow {
    folder: String,
    title: String,
    folded: bool,
    is_working_folder: bool,
    /// Ungrouped threads (all of them until `build_sidebar_layout` splits the groups out).
    threads: Vec<ThreadRow>,
    group_list: Vec<hub::ThreadGroup>,
    grouped: Vec<groups::GroupBlock>,
}

#[derive(Clone)]
struct ThreadRow {
    id: String,
    parent_id: Option<String>,
    depth: usize,
    title: String,
    state: ThreadState,
    idle_seconds: u64,
    running_seconds: Option<u64>,
    turns: usize,
    unread: bool,
    pinned: bool,
    group_id: Option<String>,
    provider: String,
    needs_approval: bool,
    /// Provider's model name, filled only for detailed rows.
    model: String,
    /// First line of the last agent message, filled only for detailed rows.
    last_reply: String,
}

/// One project in the project switcher menu, counted before pinned threads are taken out.
#[derive(Clone)]
struct SwitcherProject {
    folder: String,
    title: String,
    thread_count: usize,
    running: usize,
    needs_you: usize,
    is_working_folder: bool,
}

/// Threads shown per project before "Show N more".
const THREADS_BEFORE_SHOW_MORE: usize = 3;

/// Puts each child thread right after its parent, one level deeper. Threads whose parent is not listed stay at the top level.
fn nest_under_parents(threads: Vec<ThreadRow>) -> Vec<ThreadRow> {
    let listed_ids: std::collections::HashSet<String> = threads.iter().map(|thread| thread.id.clone()).collect();
    let is_child = |thread: &ThreadRow| thread.parent_id.as_ref().is_some_and(|parent_id| *parent_id != thread.id && listed_ids.contains(parent_id));
    let (children, roots): (Vec<ThreadRow>, Vec<ThreadRow>) = threads.into_iter().partition(|thread| is_child(thread));
    let mut ordered = Vec::new();
    for root in roots {
        append_with_children(root, 0, &children, &mut ordered);
    }
    ordered
}

fn append_with_children(mut thread: ThreadRow, depth: usize, children: &[ThreadRow], ordered: &mut Vec<ThreadRow>) {
    thread.depth = depth;
    let thread_id = thread.id.clone();
    ordered.push(thread);
    if depth >= 4 {
        return;
    }
    for child in children.iter().filter(|child| child.parent_id.as_deref() == Some(thread_id.as_str())) {
        append_with_children(child.clone(), depth + 1, children, ordered);
    }
}

#[cfg(test)]
mod tests {
    use super::relative_time;

    #[test]
    fn relative_time_picks_the_unit() {
        assert_eq!(relative_time(5), "now");
        assert_eq!(relative_time(180), "3m");
        assert_eq!(relative_time(7200), "2h");
        assert_eq!(relative_time(3 * 86400), "3d");
    }

    pub(super) fn row(id: &str, parent_id: Option<&str>) -> super::ThreadRow {
        super::ThreadRow {
            id: id.to_string(),
            parent_id: parent_id.map(str::to_string),
            depth: 0,
            title: id.to_string(),
            state: agent::thread::ThreadState::Idle,
            idle_seconds: 0,
            running_seconds: None,
            turns: 0,
            unread: false,
            pinned: false,
            group_id: None,
            provider: String::new(),
            needs_approval: false,
            model: String::new(),
            last_reply: String::new(),
        }
    }

    #[test]
    fn nesting_puts_children_under_their_parents_at_the_right_depth() {
        let rows = vec![row("a", None), row("b", Some("a")), row("c", Some("b")), row("d", Some("missing")), row("e", Some("e"))];
        let ordered = super::nest_under_parents(rows);
        let shape: Vec<(&str, usize)> = ordered.iter().map(|row| (row.id.as_str(), row.depth)).collect();
        assert_eq!(shape, vec![("a", 0), ("b", 1), ("c", 2), ("d", 0), ("e", 0)]);
    }
}

fn terminal_thread_row(thread: &claude_panel::terminal_threads::TerminalThread) -> ThreadRow {
    let now_ms = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|elapsed| elapsed.as_millis() as u64).unwrap_or(0);
    ThreadRow {
        id: crate::terminal_thread_rows::tab_id(&thread.id),
        parent_id: None,
        depth: 0,
        title: thread.title.clone(),
        state: ThreadState::Idle,
        idle_seconds: now_ms.saturating_sub(thread.created_ms) / 1000,
        running_seconds: None,
        turns: 0,
        unread: false,
        pinned: false,
        group_id: None,
        provider: thread.cli.to_lowercase(),
        needs_approval: false,
        model: String::new(),
        last_reply: String::new(),
    }
}

/// What the sidebar draws, built from the hub only when something it shows changed.
pub(crate) struct SidebarLayout {
    pinned: Vec<ThreadRow>,
    rows: Vec<ProjectRow>,
    shown_counts: Vec<usize>,
}

/// Everything besides the hub that decides how the sidebar looks.
#[derive(PartialEq)]
pub(crate) struct SidebarKey {
    search: String,
    selected_thread: Option<String>,
    sort_by_name: bool,
    show_all_projects: bool,
    detailed_threads: bool,
    project_root: String,
    expanded_thread_lists: Vec<String>,
    folded_groups: Vec<String>,
    hub_revision: u64,
}

/// Times in the rows ("3m", "1:05") move on their own, so a layout is rebuilt at least this often.
const SIDEBAR_LAYOUT_MAX_AGE: std::time::Duration = std::time::Duration::from_secs(1);

mod layout;
mod detailed_row;
mod groups;
mod project_switcher;
mod render;
mod select_mode;
mod workspace_switcher;
mod state;
pub(crate) use state::move_window_pins_to_hub;
mod rows;
mod actions;
mod menus;
pub(crate) use menus::*;
