//! The row with the branch chip and the fetch/pull/push button, and the Changes/History tabs.

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenuItem};
use gpui_kit::component::{ActiveTheme as _, Disableable as _, Sizable as _, h_flex};
use gpui_kit::*;
use gpui_kit::prelude::FluentBuilder as _;

use crate::actions::SyncAction;
use crate::git_cli::{Branch, BranchStatus};
use crate::{GitPanel, git_ops, GitTab, dialogs};

struct SyncButton {
    label: String,
    icon: gpui_kit::component::Icon,
    action: SyncAction,
    tooltip: &'static str,
}

fn sync_button(branch: &BranchStatus) -> SyncButton {
    if branch.behind > 0 {
        return SyncButton { label: format!("Pull {}", branch.behind), icon: ui::mirai_icon("arrow-down"), action: SyncAction::Pull, tooltip: "Pull with fast-forward only" };
    }
    if branch.ahead > 0 {
        return SyncButton { label: format!("Push {}", branch.ahead), icon: ui::mirai_icon("arrow-up"), action: SyncAction::Push, tooltip: "Push the commits to the remote" };
    }
    if branch.upstream.is_none() {
        return SyncButton { label: "Publish branch".to_string(), icon: ui::mirai_icon("upload"), action: SyncAction::Push, tooltip: "Push this branch to origin" };
    }
    SyncButton { label: "Fetch origin".to_string(), icon: ui::mirai_icon("download"), action: SyncAction::Fetch, tooltip: "Look for new commits on the remote" }
}

impl GitPanel {
    pub(crate) fn render_top_bar(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme().clone();
        let status = self.snapshot.as_ref().map(|snapshot| snapshot.status.branch.clone()).unwrap_or_default();
        let branches: Vec<Branch> = self.snapshot.as_ref().map(|snapshot| snapshot.branches.clone()).unwrap_or_default();
        let branch_name = if status.name == "(detached)" { "Detached HEAD".to_string() } else { status.name.clone() };
        let sync = sync_button(&status);
        let sync_action = sync.action;
        let panel = cx.entity();
        let stash_panel = panel.clone();
        let stashes: Vec<String> = self.snapshot.as_ref().map(|snapshot| snapshot.stashes.clone()).unwrap_or_default();
        h_flex()
            .flex_none()
            .px_2()
            .py_1()
            .gap_1()
            .items_center()
            .border_t_1()
            .border_color(theme.sidebar_border)
            .child(
                h_flex().flex_1().min_w_0().overflow_hidden().child(
                    Button::new("git-branch")
                        .ghost()
                        .icon(ui::mirai_icon("branch"))
                        .label(branch_name)
                        .dropdown_caret(true)
                        .tooltip("Switch branch")
                        .dropdown_menu(move |menu, _, _| branch_menu(menu, &branches, &panel)),
                ),
            )
            .child(
                Button::new("git-sync")
                    .outline()
                    .icon(sync.icon)
                    .label(sync.label)
                    .tooltip(sync.tooltip)
                    .disabled(self.busy)
                    .loading(self.busy)
                    .on_click(cx.listener(move |this, _, window, cx| this.sync(sync_action, window, cx))),
            )
            .child(
                Button::new("git-stash")
                    .ghost()
                    .with_size(ui::ICON_BUTTON)
                    .icon(ui::mirai_icon("more"))
                    .tooltip("Stash")
                    .dropdown_menu(move |menu, _, _| stash_menu(menu, &stashes, &stash_panel)),
            )
            .child(
                Button::new("git-refresh")
                    .ghost()
                    .with_size(ui::ICON_BUTTON)
                    .icon(ui::mirai_icon("refresh"))
                    .tooltip("Refresh")
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.refresh(cx);
                        cx.notify();
                    })),
            )
    }

    /// Changes / History as flat text tabs: the open one in full colour with a line under it, the count in a small pill.
    pub(crate) fn render_tabs(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme().clone();
        let changed = self.snapshot.as_ref().map_or(0, |snapshot| snapshot.status.files.len());
        let count = (changed > 0).then(|| changed.to_string());
        let changes = self.underline_tab("git-tab-changes", "Changes", count, GitTab::Changes, cx);
        let history = self.underline_tab("git-tab-history", "History", None, GitTab::History, cx);
        let branch = self.underline_tab("git-tab-branch", "Branch", None, GitTab::Branch, cx);
        h_flex()
            .flex_none()
            .h(theme::sizes::PANEL_HEADER_HEIGHT)
            .pl_2()
            .gap_3()
            .items_end()
            .border_b_1()
            .border_color(theme.sidebar_border)
            .child(changes)
            .child(history)
            .child(branch)
            .child(div().flex_1())
            .child(
                Button::new("git-open-graph")
                    .ghost()
                    .with_size(theme::sizes::PANEL_HEADER_HEIGHT - px(1.))
                    .self_center()
                    .icon(ui::mirai_icon("commit"))
                    .tooltip("Open the Git tab: branches and commit graph")
                    .on_click(cx.listener(|_, _, _, cx| cx.emit(crate::GitPanelEvent::OpenGraph))),
            )
    }

    fn underline_tab(&self, id: &'static str, label: &'static str, count: Option<String>, tab: GitTab, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme().clone();
        let selected = self.tab == tab;
        let text_color = if selected { theme.foreground } else { theme.muted_foreground };
        let hover_color = theme.foreground;
        h_flex()
            .id(id)
            .h_full()
            .gap_1p5()
            .items_center()
            .px_1()
            .border_b_2()
            .border_color(if selected { theme.foreground } else { gpui_kit::transparent_black() })
            .text_size(ui::kit::tokens::text_ui(cx))
            .text_color(text_color)
            .when(selected, |tab| tab.font_weight(FontWeight::MEDIUM))
            .when(!selected, |tab| tab.cursor_pointer().hover(move |style| style.text_color(hover_color)))
            .child(label)
            .when_some(count, |tab, count| {
                tab.child(
                    div()
                        .px_1p5()
                        .rounded_full()
                        .bg(ui::kit::tokens::secondary_fill(cx))
                        .text_xs()
                        .text_color(theme.muted_foreground)
                        .child(count),
                )
            })
            .on_click(cx.listener(move |this, _, _, cx| this.set_tab(tab, cx)))
    }
}

const STASH_ROWS_SHOWN: usize = 8;

fn stash_menu(menu: gpui_kit::component::menu::PopupMenu, stashes: &[String], panel: &Entity<GitPanel>) -> gpui_kit::component::menu::PopupMenu {
    let stash_panel = panel.clone();
    let pop_panel = panel.clone();
    let mut menu = menu
        .item(PopupMenuItem::new("Stash changes").on_click(move |_, window, cx| stash_panel.update(cx, |panel, cx| panel.stash_changes(window, cx))))
        .item(PopupMenuItem::new("Pop latest stash").disabled(stashes.is_empty()).on_click(move |_, window, cx| pop_panel.update(cx, |panel, cx| panel.pop_stash(window, cx))));
    if !stashes.is_empty() {
        menu = menu.separator().label(format!("Stashes ({})", stashes.len()));
    }
    for (index, stash) in stashes.iter().enumerate().take(STASH_ROWS_SHOWN) {
        menu = stash_entry_items(menu, index, stash, panel);
    }
    ui::picker_menu(menu)
}

fn stash_entry_items(menu: gpui_kit::component::menu::PopupMenu, index: usize, stash: &str, panel: &Entity<GitPanel>) -> gpui_kit::component::menu::PopupMenu {
    let apply_panel = panel.clone();
    let pop_panel = panel.clone();
    let drop_panel = panel.clone();
    let name = git_ops::stash_ref(index);
    menu.separator()
        .label(stash.to_string())
        .item(PopupMenuItem::new(format!("Apply {name}")).on_click(move |_, window, cx| apply_panel.update(cx, |panel, cx| panel.apply_stash_at(index, window, cx))))
        .item(PopupMenuItem::new(format!("Pop {name}")).on_click(move |_, window, cx| pop_panel.update(cx, |panel, cx| panel.pop_stash_at(index, window, cx))))
        .item(PopupMenuItem::new(format!("Drop {name}\u{2026}")).on_click(move |_, window, cx| drop_panel.update(cx, |panel, cx| panel.confirm_drop_stash(index, window, cx))))
}

fn branch_menu(menu: gpui_kit::component::menu::PopupMenu, branches: &[Branch], panel: &Entity<GitPanel>) -> gpui_kit::component::menu::PopupMenu {
    let mut menu = menu.label("Switch branch");
    for branch in branches {
        let panel = panel.clone();
        let name = branch.name.clone();
        menu = menu.item(PopupMenuItem::new(branch.name.clone()).checked(branch.current).on_click(move |_, window, cx| {
            if !name.is_empty() {
                panel.update(cx, |panel, cx| panel.switch_branch(name.clone(), window, cx));
            }
        }));
    }
    let panel = panel.clone();
    menu = menu.separator().item(PopupMenuItem::new("New branch\u{2026}").on_click(move |_, window, cx| dialogs::ask_branch_name(&panel, window, cx)));
    ui::picker_menu(menu)
}
