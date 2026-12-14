//! The row on top of the thread composer: project, branch, commit on the left; rules, worktree, editor on the right.

use std::sync::atomic::{AtomicU32, Ordering};

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenuItem};
use gpui_kit::component::theme::Theme;
use gpui_kit::component::{ActiveTheme as _, Icon, Sizable as _, Size, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use ui::kit::tokens;

use crate::MiraiWindow;
use crate::composer_kit::BOX_PADDING;

const STRIP_HEIGHT: Pixels = px(30.);
/// Below this strip width the tools move to a second row.
const TWO_ROW_BELOW: f32 = 400.;
/// Below this width the folder path and the "Local" label are dropped, so everything fits one row.
const COMPACT_BELOW: f32 = 600.;
static STRIP_WIDTH: AtomicU32 = AtomicU32::new(0);
const SQUARE_BUTTON: Pixels = px(32.);

/// "F:/…/29-10-2026/mirai" from "F:/a/b/29-10-2026/mirai".
fn short_path(folder: &str) -> String {
    let parts: Vec<&str> = folder.split(['/', '\\']).filter(|part| !part.is_empty()).collect();
    if parts.len() > 3 {
        return format!("{}/…/{}/{}", parts[0], parts[parts.len() - 2], parts[parts.len() - 1]);
    }
    parts.join("/")
}

fn button_border(theme: &Theme) -> Hsla {
    ui::synara::hairline(theme)
}

fn square_button(id: &'static str, icon: Icon, tooltip: &'static str, theme: &Theme) -> Button {
    Button::new(id)
        .ghost()
        .with_size(Size::Size(SQUARE_BUTTON))
        .icon(icon.size(tokens::ICON).text_color(theme.muted_foreground))
        .rounded(px(3.))
        .border_1()
        .border_color(button_border(theme))
        .tooltip(tooltip)
}

fn picker_button(id: &'static str, tooltip: &'static str) -> Button {
    Button::new(id).ghost().small().rounded(px(3.)).tooltip(tooltip)
}

fn divider(theme: &Theme) -> Div {
    div().w(px(1.)).h(px(14.)).mx(px(2.)).bg(ui::synara::hairline(theme))
}

impl MiraiWindow {
    /// Shows the explorer in the right dock and selects the active file in its tree.
    fn open_project_in_editor(&mut self, cx: &mut Context<Self>) {
        self.open_dock_pane(crate::dock_tabs::DockPane::Explorer, cx);
        let active_path = self.editor_pane.read(cx).active_file_path().map(std::path::Path::to_path_buf);
        if let Some(path) = active_path {
            self.project_panel.update(cx, |panel, cx| panel.reveal_now(&path, cx));
        }
    }

    pub(crate) fn render_context_strip(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme().clone();
        let strip_width = STRIP_WIDTH.load(Ordering::Relaxed) as f32;
        let compact = strip_width > 0. && strip_width < COMPACT_BELOW;
        let folder = self.project_root.clone();
        let recent: Vec<(String, String)> = {
            let hub = self.hub.read();
            hub.recent_folders
                .iter()
                .map(|recent| (recent.clone(), hub.project_for_folder(recent).map(|(_, name)| name).unwrap_or_else(|| crate::short_folder_name(recent))))
                .collect()
        };
        let view = cx.entity();
        let current_folder = folder.clone();
        let changed = self.git_panel.read(cx).changed_count();
        let name = crate::short_folder_name(&folder);
        // Shrinks and clips (path first) when the branch and commit buttons need the room, never overlapping them.
        let project_label = h_flex()
            .min_w_0()
            .overflow_hidden()
            .gap(px(6.))
            .items_center()
            .child(ui::mirai_icon("folder").text_color(theme.muted_foreground))
            .child(div().flex_none().text_color(theme.foreground).child(name))
            .when(!compact, |label| label.child(div().max_w(px(140.)).min_w_0().truncate().text_color(theme.muted_foreground).child(short_path(&folder))))
            .child(ui::mirai_icon("chevron-down").text_color(theme.muted_foreground));
        let branch_label = self.git_branch.clone().map(|branch| {
            h_flex()
                .gap(px(6.))
                .items_center()
                .child(ui::mirai_icon("branch").text_color(theme.muted_foreground))
                .child(div().text_color(theme.foreground).child(branch))
                .child(ui::mirai_icon("chevron-down").text_color(theme.muted_foreground))
        });
        let accent = theme.primary;
        let commit_label = h_flex()
            .gap(px(6.))
            .items_center()
            .child(ui::mirai_icon("commit").text_color(accent))
            .child(div().text_color(accent).child(format!("Commit {changed}")));

        let linked_to_server = crate::editor_header::is_linked_to_server(std::path::Path::new(&folder));
        let right_tools = h_flex()
            .flex_none()
            .gap(px(4.))
            .items_center()
            .when(linked_to_server, |tools| {
                tools.child(square_button("strip-deploy", ui::mirai_icon("deploy"), "Deploy changes…", &theme).on_click(cx.listener(|this, _, window, cx| this.open_deploy_drawer(window, cx))))
            })
            .child(square_button("strip-rules", ui::mirai_icon("rules"), "Project rules", &theme).on_click(cx.listener(|this, _, window, cx| crate::rules_view::open_rules_drawer(this, window, cx))))
            .child(square_button("strip-worktree", ui::mirai_icon("worktree"), "New worktree", &theme).on_click(cx.listener(|this, _, window, cx| this.ask_worktree_branch(window, cx))))
            .child(square_button("strip-editor", ui::mirai_icon("editor"), "Open in Mirai editor", &theme).on_click(cx.listener(|this, _, _, cx| this.open_project_in_editor(cx))));
        let local_label = div().px(px(6.)).flex_none().text_color(theme.muted_foreground).child("Local");

        let project_part = h_flex()
            .min_w_0()
            .overflow_hidden()
            .items_center()
            .child(picker_button("strip-project", "Switch project: opens a new thread").min_w_0().child(project_label).dropdown_menu(move |menu, _, _| {
                let mut menu = menu;
                for (project_folder, name) in &recent {
                    let (view, target) = (view.clone(), project_folder.clone());
                    let is_current = agent::projects::same_folder(project_folder, &current_folder);
                    menu = menu.item(PopupMenuItem::new(name.clone()).checked(is_current).on_click(move |_, _, cx| {
                        view.update(cx, |this, cx| this.set_active_project(target.clone(), cx));
                    }));
                }
                ui::picker_menu(menu)
            }));
        let branch_part = h_flex()
            .flex_none()
            .gap(px(4.))
            .items_center()
            .children(branch_label.map(|label| picker_button("strip-branch", "Git changes").child(label).on_click(cx.listener(|this, _, _, cx| this.show_git_panel(cx)))))
            .when(changed > 0, |row| {
                row.child(
                    picker_button("strip-commit", "Review and commit changes")
                        .child(commit_label)
                        .bg(accent.opacity(0.14))
                        .border_1()
                        .border_color(button_border(&theme))
                        .on_click(cx.listener(|this, _, window, cx| this.open_commit_drawer(window, cx))),
                )
            });
        let left_group = (project_part, branch_part);

        let two_rows = STRIP_WIDTH.load(Ordering::Relaxed) as f32 > 0. && (STRIP_WIDTH.load(Ordering::Relaxed) as f32) < TWO_ROW_BELOW;
        let width_probe = canvas(
            move |bounds, window, _| {
                let width = f32::from(bounds.size.width) as u32;
                let old = STRIP_WIDTH.swap(width, Ordering::Relaxed);
                let was_narrow = (old as f32) < TWO_ROW_BELOW;
                let is_narrow = (width as f32) < TWO_ROW_BELOW;
                if was_narrow != is_narrow || old == 0 {
                    window.refresh();
                }
            },
            |_, _, _, _| {},
        )
        .absolute()
        .size_full();
        let strip_row = || h_flex().min_h(STRIP_HEIGHT).px(px(10.)).py(px(2.)).gap(px(4.)).items_center().justify_between();

        let body = if two_rows {
            let (project_part, branch_part) = left_group;
            v_flex()
                .child(strip_row().border_b_1().border_color(ui::synara::hairline(&theme)).child(project_part).child(branch_part))
                .child(strip_row().child(right_tools).child(local_label))
        } else {
            let (project_part, branch_part) = left_group;
            v_flex().child(
                strip_row()
                    .child(h_flex().min_w_0().gap(px(4.)).items_center().child(project_part).child(divider(&theme)).child(branch_part))
                    .child(h_flex().flex_none().gap(px(4.)).items_center().child(right_tools).when(!compact, |tools| tools.child(local_label))),
            )
        };

        div()
            .relative()
            .flex_none()
            .text_size(px(12.))
            .child(width_probe)
            .child(body)
            .mx(-BOX_PADDING)
            .mt(-BOX_PADDING)
            .border_b_1()
            .border_color(ui::synara::hairline(&theme))
    }
}
