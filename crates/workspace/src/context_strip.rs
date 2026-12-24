//! The row on top of the thread composer: branch and commit on the left; rules and worktree on the right.
//! Projects are switched only from the title bar menu.

use std::sync::atomic::{AtomicU32, Ordering};

use gpui_kit::component::button::{Button, ButtonVariants as _};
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
static STRIP_WIDTH: AtomicU32 = AtomicU32::new(0);
const SQUARE_BUTTON: Pixels = px(32.);

fn square_button(id: &'static str, icon: Icon, tooltip: &'static str, theme: &Theme) -> Button {
    Button::new(id)
        .ghost()
        .with_size(Size::Size(SQUARE_BUTTON))
        .icon(icon.size(tokens::ICON).text_color(theme.muted_foreground))
        .rounded(ui::kit::tokens::radius_md())
        .tooltip(tooltip)
}

fn picker_button(id: &'static str, tooltip: &'static str) -> Button {
    Button::new(id).ghost().small().rounded(ui::kit::tokens::radius_md()).tooltip(tooltip)
}

impl MiraiWindow {
    pub(crate) fn render_context_strip(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme().clone();
        let folder = self.project_root.clone();
        let changed = self.git_panel.read(cx).changed_count();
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
            .child(square_button("strip-issue", ui::mirai_icon("issue"), "Start from GitHub issue…", &theme).on_click(cx.listener(|this, _, window, cx| this.open_issue_picker(window, cx))))
            .child(square_button("strip-worktree", ui::mirai_icon("worktree"), "New worktree", &theme).on_click(cx.listener(|this, _, window, cx| this.ask_worktree_branch(window, cx))));

        let branch_part = h_flex()
            .flex_none()
            .gap(px(4.))
            .items_center()
            .children(branch_label.map(|label| picker_button("strip-branch", "Git changes").child(label).on_click(cx.listener(|this, _, _, cx| this.show_git_panel(cx)))))
            .when(changed > 0, |row| {
                row.child(
                    picker_button("strip-commit", "Review and commit changes")
                        .child(commit_label)
                        .on_click(cx.listener(|this, _, window, cx| this.open_commit_drawer(window, cx))),
                )
            });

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
            v_flex()
                .child(strip_row().child(branch_part))
                .child(strip_row().child(right_tools))
        } else {
            v_flex().child(
                strip_row()
                    .child(branch_part)
                    .child(h_flex().flex_none().gap(px(4.)).items_center().child(right_tools)),
            )
        };

        div()
            .relative()
            .flex_none()
            .text_size(ui::kit::scale::TypeStyle::Body.size(cx))
            .child(width_probe)
            .child(body)
            .mx(-BOX_PADDING)
            .mt(-BOX_PADDING)
    }
}
