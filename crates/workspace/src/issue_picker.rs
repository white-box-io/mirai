//! "Start from GitHub issue…": lists the repo's open issues (gh), and Enter makes a worktree on
//! `issue/<n>-<slug>`, adds it as a project and opens a thread there with the issue as its first message.

use gpui_kit::component::command::{Command, CommandItem, CommandState};
use gpui_kit::component::{ActiveTheme as _, Sizable as _, WindowExt as _, h_flex};
use gpui_kit::*;
use std::path::PathBuf;

use git_panel::github_issues::{GithubIssue, IssueState, issue_branch, issue_prompt, list_issues};

use crate::issue_worktree::{create_issue_worktree, start_issue_thread};
use crate::keymap::StartFromIssue;
use crate::{MiraiWindow, NoticeExt as _, fuzzy};

const MAX_ISSUES: usize = 200;

type OnPick = std::rc::Rc<dyn Fn(GithubIssue, &mut Window, &mut App)>;

pub struct IssuePicker {
    state: Entity<CommandState>,
    issues: Vec<GithubIssue>,
    /// Shown instead of the list while loading, or when gh failed.
    status: Option<String>,
    query: String,
    rows: Vec<(usize, Vec<usize>)>,
    on_pick: OnPick,
    _load: Task<()>,
}

impl IssuePicker {
    fn new(root: PathBuf, on_pick: OnPick, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let state = cx.new(|cx| CommandState::new(window, cx));
        let load = cx.spawn(async move |this, cx| {
            let result = cx.background_executor().spawn(async move { list_issues(&root, IssueState::Open, "", MAX_ISSUES) }).await;
            let _ = this.update(cx, |picker, cx| {
                match result {
                    Ok(issues) if issues.is_empty() => picker.status = Some("No open issues".to_string()),
                    Ok(issues) => {
                        picker.issues = issues;
                        picker.status = None;
                    }
                    Err(error) => picker.status = Some(first_line(&error)),
                }
                picker.refresh_rows();
                cx.notify();
            });
        });
        Self { state, issues: Vec::new(), status: Some("Reading issues…".to_string()), query: String::new(), rows: Vec::new(), on_pick, _load: load }
    }

    fn set_query(&mut self, query: &str, cx: &mut Context<Self>) {
        self.query = query.to_string();
        self.refresh_rows();
        cx.notify();
    }

    /// Matches "#12" or "12" by number, else fuzzy on the title; newest first with no query.
    fn refresh_rows(&mut self) {
        let query = self.query.trim().trim_start_matches('#');
        if query.is_empty() {
            self.rows = (0..self.issues.len()).map(|index| (index, Vec::new())).collect();
            return;
        }
        if let Ok(number) = query.parse::<u64>() {
            self.rows = self.issues.iter().enumerate().filter(|(_, issue)| issue.number.to_string().starts_with(&number.to_string())).map(|(index, _)| (index, Vec::new())).collect();
            return;
        }
        let mut found: Vec<(i32, usize, Vec<usize>)> =
            self.issues.iter().enumerate().filter_map(|(index, issue)| fuzzy::fuzzy_match(&issue.title, query).map(|hit| (hit.score, index, hit.positions))).collect();
        found.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
        self.rows = found.into_iter().map(|(_, index, positions)| (index, positions)).collect();
    }

    fn items(&self) -> Vec<CommandItem> {
        self.rows
            .iter()
            .map(|(index, positions)| {
                let (issue, positions) = (self.issues[*index].clone(), positions.clone());
                CommandItem::new().child(move |_, cx| issue_row(&issue, &positions, cx))
            })
            .collect()
    }

    fn input_focus(&self, cx: &App) -> FocusHandle {
        self.state.read(cx).focus_handle(cx)
    }
}

fn first_line(text: &str) -> String {
    text.lines().find(|line| !line.trim().is_empty()).unwrap_or("Could not read issues").trim().to_string()
}

fn issue_row(issue: &GithubIssue, positions: &[usize], cx: &App) -> impl IntoElement + use<> {
    let theme = cx.theme();
    let labels = issue.labels.iter().map(|label| label.name.as_str()).collect::<Vec<_>>().join(", ");
    h_flex()
        .flex_1()
        .min_w_0()
        .gap_2()
        .items_center()
        .child(ui::mirai_icon("issue").small().text_color(theme.success))
        .child(div().flex_none().text_xs().text_color(theme.muted_foreground).child(format!("#{}", issue.number)))
        .child(div().flex_1().min_w_0().truncate().child(crate::file_finder::bold_matches(&issue.title, positions)))
        .child(div().flex_none().max_w(px(160.)).truncate().text_xs().text_color(theme.muted_foreground).child(labels))
}

impl Render for IssuePicker {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let picker = cx.weak_entity();
        let confirm = picker.clone();
        let empty = self.status.clone().unwrap_or_else(|| "No matching issue".to_string());
        let close_on_escape = |event: &KeyDownEvent, window: &mut Window, cx: &mut App| {
            if event.keystroke.key == "escape" {
                window.close_dialog(cx);
                cx.stop_propagation();
            }
        };
        let list = Command::new(&self.state)
            .bordered(false)
            .rounded(cx.theme().radius_lg)
            .filterable(false)
            .placeholder("Start from GitHub issue… (title or #number)")
            .max_h(px(360.))
            .items(self.items())
            .empty(move |_, _, cx| ui::muted_row(empty.clone(), cx))
            .on_query(move |query, _, cx| {
                let _ = picker.update(cx, |picker, cx| picker.set_query(query, cx));
            })
            .on_confirm(move |index, window, cx| {
                let Ok(Some((issue, on_pick))) = confirm.update(cx, |picker, _| {
                    picker.rows.get(index.row).map(|(row, _)| (picker.issues[*row].clone(), picker.on_pick.clone()))
                }) else {
                    return;
                };
                window.close_dialog(cx);
                on_pick(issue, window, cx);
            });
        div().capture_key_down(close_on_escape).child(list)
    }
}

impl MiraiWindow {
    pub(crate) fn on_start_from_issue(&mut self, _: &StartFromIssue, window: &mut Window, cx: &mut Context<Self>) {
        self.open_issue_picker(window, cx);
    }

    pub(crate) fn open_issue_picker(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.project_root.is_empty() {
            self.hub.read_notice("Open a project folder first".to_string());
            return;
        }
        let root = PathBuf::from(&self.project_root);
        let mirai = cx.entity().downgrade();
        let on_pick: OnPick = std::rc::Rc::new(move |issue, _, cx| {
            let _ = mirai.update(cx, |this, cx| this.start_issue(issue, cx));
        });
        let picker = cx.new(|cx| IssuePicker::new(root, on_pick, window, cx));
        let focus_picker = picker.clone();
        window.defer(cx, move |window, cx| focus_picker.read(cx).input_focus(cx).focus(window, cx));
        agent::sounds::play(agent::sounds::Sound::DialogOpen);
        window.open_dialog(cx, move |dialog, _, _| {
            let picker = picker.clone();
            dialog.close_button(false).p_0().content(move |content, _, _| content.child(picker.clone()))
        });
    }

    fn start_issue(&mut self, issue: GithubIssue, cx: &mut Context<Self>) {
        let project = PathBuf::from(&self.project_root);
        let branch = issue_branch(issue.number, &issue.title);
        let prompt = issue_prompt(&issue);
        let hub = self.hub.clone();
        hub.read_notice(format!("Creating worktree {branch} for issue #{}…", issue.number));
        cx.notify();
        cx.spawn(async move |this, cx| {
            let branch_for_git = branch.clone();
            let created = cx.background_executor().spawn(async move { create_issue_worktree(&project, &branch_for_git) }).await;
            let folder = match created {
                Ok(folder) => folder,
                Err(message) => return hub.read_notice(format!("Worktree failed: {}", first_line(&message))),
            };
            match start_issue_thread(hub.clone(), &folder, None, prompt).await {
                Ok((folder, thread_id)) => {
                    hub.read_notice(format!("Issue #{} started on {branch}", issue.number));
                    let _ = this.update(cx, |this, cx| {
                        this.set_active_project(folder, cx);
                        this.open_thread(thread_id, cx);
                    });
                }
                Err(message) => hub.read_notice(format!("Could not start the issue thread: {}", first_line(&message))),
            }
        })
        .detach();
    }
}
