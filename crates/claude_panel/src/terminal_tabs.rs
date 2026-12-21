//! Several Claude Code sessions in the Terminal view: a Zed-style tab strip, one terminal per tab.
//! Only the active tab is drawn; the other sessions keep running. Dropping a tab's view stops its process.

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::theme::Theme;
use gpui_kit::component::{ActiveTheme as _, Sizable as _, h_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::ClaudePanel;
use crate::adapter::{self, LeaderAccount, LeaderCli, LeaderLaunch};
use crate::cline_sessions;
use crate::saved_sessions::{self, SavedPanel, SavedTab};

const CLINE_WATCH_STEP: std::time::Duration = std::time::Duration::from_secs(5);
const CLINE_WATCH_TRIES: usize = 360;

/// Added to each Claude session's system prompt.
const LEADER_NOTE: &str = "[Mirai] You are the leader inside Mirai. Plan the work, then give it to free workers with the `mirai` MCP tools: \
agent_pick or agents_list (check scorecard), task_start or task_batch (set `owns` per worker), thread_wait, review_list, \
thread_diff, then review_fix if something is wrong. Review every diff. Write code yourself only for tiny edits or after a worker failed twice. Every worker task says: Do NOT use SSH or any server. \
Workers never upload files.\n\n";

actions!(claude_panel, [NewTerminalTab, CloseTerminalTab, NextTerminalTab, PreviousTerminalTab, SplitTerminalRight, SplitTerminalDown]);

pub const KEY_CONTEXT: &str = "ClaudePanel";

const CLOSE_BUTTON: Pixels = px(24.);
const TAB_MAX_WIDTH: Pixels = px(160.);

pub fn bind_keys(cx: &mut App) {
    cx.bind_keys(default_bindings());
}

/// The terminal panel's shortcuts (Mirai's shortcut check reads these too).
pub fn default_bindings() -> Vec<KeyBinding> {
    vec![
        KeyBinding::new("ctrl-shift-t", NewTerminalTab, Some(KEY_CONTEXT)),
        KeyBinding::new("enter", crate::launcher::OpenLauncherTerminal, Some(crate::launcher::LAUNCHER_CONTEXT)),
        KeyBinding::new("ctrl-shift-w", CloseTerminalTab, Some(KEY_CONTEXT)),
        KeyBinding::new("ctrl-tab", NextTerminalTab, Some(KEY_CONTEXT)),
        KeyBinding::new("ctrl-shift-tab", PreviousTerminalTab, Some(KEY_CONTEXT)),
        KeyBinding::new("ctrl-shift-5", SplitTerminalRight, Some(KEY_CONTEXT)),
        KeyBinding::new("ctrl-shift--", SplitTerminalDown, Some(KEY_CONTEXT)),
    ]
}

/// A project a session works in: (folder, display name).
pub(crate) type SessionProject = (String, String);

/// One leader session. A tab restored at start has no process until it is first shown, so a start with
/// many saved tabs runs only the one on screen.
pub(crate) struct TerminalTab {
    pub(crate) view: Option<Entity<terminal::TerminalView>>,
    number: usize,
    pub(crate) cli: LeaderCli,
    account: Option<LeaderAccount>,
    project: Option<SessionProject>,
    /// Cline only: the model its session reports, shown in the panel header.
    pub(crate) current_model: Option<String>,
    /// Claude only: its session id, so the same conversation reopens after a restart of Mirai.
    claude_session: Option<String>,
    /// Cline only: the id Cline gave its session (found after the first message), resumed with `--id`.
    cline_session: Option<String>,
    /// Codex only: its rollout session id, once known.
    pub(crate) codex_session: Option<String>,
    /// The saved terminal thread this tab shows; None for plain command tabs.
    pub(crate) thread_id: Option<String>,
    /// Shown in the thread area; the dock hides the tab.
    pub(crate) in_thread_view: bool,
    /// Restored from the last close: reopen the earlier conversation when the process starts.
    resume_on_start: bool,
    /// A plain command (an ssh session, for example) instead of a leader CLI: fixed title, never saved.
    custom: Option<CustomCommand>,
    /// The process waits for the saved-session check that runs off the UI thread.
    starting: bool,
    /// Cline only, while its session id is unknown: the folder and start time (ms) the session is matched on.
    cline_watch: Option<(String, u64)>,
    _subscription: Option<Subscription>,
    /// A second pane (its own shell) beside or under `view`.
    split: Option<tab_split::TabSplit>,
}

struct CustomCommand {
    title: String,
    command: terminal::TerminalCommand,
}

/// The leader note, then the same rules every Mirai thread gets (Mirai's own, global, project).
fn leader_note_for(project: Option<&SessionProject>) -> String {
    let note = match project {
        Some((folder, name)) => format!("{LEADER_NOTE}You lead workers for project {name} ({folder}). Only work in this folder."),
        None => LEADER_NOTE.to_string(),
    };
    let rules = agent::brain::leader_rules(project.map(|(folder, _)| folder.as_str()));
    format!("{}\n\nFollow these rules:\n<rules>\n{rules}\n</rules>", note.trim_end())
}

fn new_claude_session(cli: LeaderCli) -> Option<String> {
    (cli == LeaderCli::Claude).then(|| uuid::Uuid::new_v4().to_string())
}

/// Start times of the other Cline tabs in the same folder that began waiting before this one and still have no session.
fn earlier_cline_starts(tabs: &[TerminalTab], tab_number: usize, working_folder: &str, since_millis: u64) -> Vec<u64> {
    let wanted_folder = cline_sessions::same_folder_key(working_folder);
    let others = tabs.iter().filter(|tab| tab.number != tab_number && tab.cline_session.is_none());
    let watches = others.filter_map(|tab| tab.cline_watch.as_ref());
    watches.filter(|(folder, started)| *started <= since_millis && cline_sessions::same_folder_key(folder) == wanted_folder).map(|(_, started)| *started).collect()
}

/// A saved tab back as a tab without a process. None when its CLI or account is gone (or disabled).
fn restored_tab(saved: &SavedTab) -> Option<TerminalTab> {
    let cli = LeaderCli::from_label(&saved.cli)?;
    let account = match &saved.account_id {
        Some(id) => Some(adapter::accounts_for(cli).into_iter().find(|account| &account.id == id)?),
        None => None,
    };
    let claude_session = match cli {
        LeaderCli::Claude => saved.claude_session.clone().or_else(|| new_claude_session(cli)),
        _ => None,
    };
    let cline_session = match cli {
        LeaderCli::Cline => saved.cline_session.clone(),
        _ => None,
    };
    let codex_session = match cli {
        LeaderCli::Codex => saved.codex_session.clone(),
        _ => None,
    };
    Some(TerminalTab {
        view: None,
        number: saved.number,
        cli,
        account,
        project: saved.project.clone(),
        current_model: None,
        claude_session,
        cline_session,
        codex_session,
        thread_id: saved.thread_id.clone(),
        in_thread_view: saved.in_thread_view,
        resume_on_start: true,
        custom: None,
        starting: false,
        cline_watch: None,
        _subscription: None,
        split: None,
    })
}

/// A tab for a stored terminal thread, started with its earlier conversation resumed.
pub(crate) fn tab_from_thread(thread: &crate::terminal_threads::TerminalThread, number: usize) -> Option<TerminalTab> {
    let cli = LeaderCli::from_label(&thread.cli)?;
    Some(TerminalTab {
        view: None,
        number,
        cli,
        account: None,
        project: Some((thread.folder.clone(), thread.project.clone())),
        current_model: None,
        claude_session: thread.claude_session.clone(),
        cline_session: thread.cline_session.clone(),
        codex_session: thread.codex_session.clone(),
        thread_id: Some(thread.id.clone()),
        in_thread_view: false,
        resume_on_start: true,
        custom: None,
        starting: false,
        cline_watch: None,
        _subscription: None,
        split: None,
    })
}

fn saved_tab(tab: &TerminalTab) -> SavedTab {
    SavedTab {
        number: tab.number,
        cli: tab.cli.label().to_string(),
        account_id: tab.account.as_ref().map(|account| account.id.clone()),
        project: tab.project.clone(),
        claude_session: tab.claude_session.clone(),
        cline_session: tab.cline_session.clone(),
        codex_session: tab.codex_session.clone(),
        thread_id: tab.thread_id.clone(),
        in_thread_view: tab.in_thread_view,
    }
}

/// The Claude session whose transcript decides the resume; the disk is read off the UI thread.
fn claude_session_to_check(tab: &TerminalTab) -> Option<String> {
    if !tab.resume_on_start || tab.cli != LeaderCli::Claude {
        return None;
    }
    tab.claude_session.clone()
}

/// The other CLIs fall back to a new session themselves, so they need no disk check.
fn resume_without_disk_check(tab: &TerminalTab) -> bool {
    tab.resume_on_start && tab.cli != LeaderCli::Claude
}

mod tab_start;
mod tab_watch;
mod tab_actions;
mod tab_extension;
mod tab_split;
mod tab_widgets;
use tab_widgets::*;
