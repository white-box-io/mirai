//! Git diffs as tabs next to the file tabs in the Explorer pane.

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::menu::{ContextMenuExt as _, PopupMenuItem};
use gpui_kit::component::{ActiveTheme as _, Sizable as _, h_flex};
use gpui_kit::*;
use office::side_by_side::SideRow;
use std::path::Path;

use crate::MiraiWindow;
use crate::diff_view::DiffView;
use crate::dock_tabs::DockPane;
use crate::file_tabs::tab_shell;

const CLOSE_BUTTON: Pixels = px(24.);
const TAB_LABEL_MAX_WIDTH: Pixels = px(180.);

struct GitDiffTab {
    key: String,
    label: String,
    view: Entity<DiffView>,
}

#[derive(Default)]
pub(crate) struct GitDiffTabs {
    items: Vec<GitDiffTab>,
    active: Option<usize>,
}

impl GitDiffTabs {
    pub(crate) fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    pub(crate) fn is_showing(&self) -> bool {
        self.active.is_some_and(|index| index < self.items.len())
    }

    pub(crate) fn active_view(&self) -> Option<Entity<DiffView>> {
        self.active.and_then(|index| self.items.get(index)).map(|tab| tab.view.clone())
    }

    pub(crate) fn hide(&mut self) {
        self.active = None;
    }

    fn open(&mut self, key: String, label: String, view: Entity<DiffView>) {
        match self.items.iter().position(|tab| tab.key == key) {
            Some(index) => {
                self.items[index].view = view;
                self.active = Some(index);
            }
            None => {
                self.items.push(GitDiffTab { key, label, view });
                self.active = Some(self.items.len() - 1);
            }
        }
    }

    pub(crate) fn close_all(&mut self) {
        self.items.clear();
        self.active = None;
    }

    fn keep_only(&mut self, index: usize) {
        if index >= self.items.len() {
            return;
        }
        let kept = self.items.swap_remove(index);
        self.items = vec![kept];
        self.active = Some(0);
    }

    fn close(&mut self, index: usize) {
        if index >= self.items.len() {
            return;
        }
        let count_before = self.items.len();
        self.items.remove(index);
        self.active = match self.active {
            Some(active) if active == index => next_active_after_close(count_before, index),
            Some(active) if active > index => Some(active - 1),
            other => other,
        };
    }
}

/// The tab that becomes active after closing `closed`: the next one, else the previous one, else none.
fn next_active_after_close(count_before: usize, closed: usize) -> Option<usize> {
    if closed + 1 < count_before {
        Some(closed)
    } else {
        closed.checked_sub(1)
    }
}

#[::core::prelude::v1::test]
fn next_active_after_close_picks_neighbour() {
    assert_eq!(next_active_after_close(3, 0), Some(0));
    assert_eq!(next_active_after_close(3, 1), Some(1));
    assert_eq!(next_active_after_close(3, 2), Some(1));
    assert_eq!(next_active_after_close(2, 1), Some(0));
    assert_eq!(next_active_after_close(1, 0), None);
}

impl MiraiWindow {
    pub(crate) fn open_git_diff_tab(&mut self, title: String, rows: Vec<SideRow>, window: &mut Window, cx: &mut Context<Self>) {
        let mirai = cx.entity().downgrade();
        let view = cx.new(|cx| DiffView::local(rows, title.clone(), mirai, cx));
        let shown_path = title.split("  ").next().unwrap_or(&title);
        let file_name = Path::new(shown_path).file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_else(|| title.clone());
        if crate::diff_hunk_actions::is_working_copy_title(&title) {
            if let Some(top) = self.git_panel.read(cx).repo_top() {
                let path = crate::diff_hunk_actions::path_from_title(&title).to_string();
                view.update(cx, |diff, _| diff.enable_hunk_actions(top, path));
            }
        }
        let focus_handle = view.read(cx).focus_handle();
        self.git_diffs.open(title, format!("{file_name} (diff)"), view);
        if !self.dock.shows(DockPane::Git) {
            self.open_dock_pane(DockPane::Explorer, cx);
        }
        window.defer(cx, move |window, cx| window.focus(&focus_handle, cx));
        cx.notify();
    }

    pub(crate) fn close_active_git_diff(&mut self, cx: &mut Context<Self>) {
        if let Some(index) = self.git_diffs.active {
            self.close_git_diff_tab(index, cx);
        }
    }

    fn close_git_diff_tab(&mut self, index: usize, cx: &mut Context<Self>) {
        self.git_diffs.close(index);
        cx.notify();
    }

    pub(crate) fn close_all_tabs(&mut self, cx: &mut Context<Self>) {
        self.close_all_file_tabs(cx);
        self.git_diffs.close_all();
        cx.notify();
    }

    fn close_others_git_diff_tab(&mut self, keep: usize, cx: &mut Context<Self>) {
        self.close_all_file_tabs(cx);
        self.git_diffs.keep_only(keep);
        cx.notify();
    }

    fn show_git_diff_tab(&mut self, index: usize, cx: &mut Context<Self>) {
        self.git_diffs.active = Some(index);
        cx.notify();
    }

    pub(crate) fn render_git_diff_tabs(&mut self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let theme = cx.theme().clone();
        let view = cx.entity();
        let labels: Vec<(usize, String, bool)> = self.git_diffs.items.iter().enumerate().map(|(index, tab)| (index, tab.label.clone(), self.git_diffs.active == Some(index))).collect();
        labels
            .into_iter()
            .map(|(index, label, active)| {
                let menu_view = view.clone();
                tab_shell(SharedString::from(format!("git-diff-tab-{index}")), active, &theme)
                    .child(div().min_w_0().max_w(TAB_LABEL_MAX_WIDTH).truncate().child(label))
                    .child(
                        h_flex().size(CLOSE_BUTTON).mr(px(-6.)).flex_none().child(
                            Button::new(("close-git-diff", index))
                                .ghost()
                                .with_size(CLOSE_BUTTON)
                                .rounded(ui::kit::tokens::button_radius())
                                .icon(ui::mirai_icon("close").text_color(theme.muted_foreground))
                                .tooltip("Close")
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    cx.stop_propagation();
                                    this.close_git_diff_tab(index, cx);
                                })),
                        ),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| this.show_git_diff_tab(index, cx)))
                    .on_mouse_up(MouseButton::Middle, cx.listener(move |this, _, _, cx| this.close_git_diff_tab(index, cx)))
                    .context_menu(move |popup, _, _| {
                        let close_view = menu_view.clone();
                        let others_view = menu_view.clone();
                        popup
                            .item(PopupMenuItem::new("Close").on_click(move |_, _, cx| close_view.update(cx, |this, cx| this.close_git_diff_tab(index, cx))))
                            .item(PopupMenuItem::new("Close others").on_click(move |_, _, cx| others_view.update(cx, |this, cx| this.close_others_git_diff_tab(index, cx))))
                    })
                    .into_any_element()
            })
            .collect()
    }
}
