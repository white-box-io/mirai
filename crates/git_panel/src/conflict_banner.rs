//! Banners above the file list: merge conflicts, a merge ready to finish, branches that diverged.

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{Disableable as _, h_flex, v_flex};
use gpui_kit::*;

use crate::git_ops::InProgress;
use crate::panel_pieces::{CONTROL_HEIGHT, list_row};
use crate::GitPanel;

impl GitPanel {
    pub(crate) fn render_banners(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if let Some(message) = self.login_notice.clone() {
            return Some(self.render_login_banner(message, cx).into_any_element());
        }
        let snapshot = self.snapshot.as_ref()?;
        let conflicted = self.conflicted_files();
        let branch = &snapshot.status.branch;
        if !conflicted.is_empty() {
            return Some(self.render_conflict_banner(&conflicted, cx).into_any_element());
        }
        if let Some(kind) = snapshot.in_progress {
            return Some(self.render_continue_banner(kind, cx).into_any_element());
        }
        if branch.ahead > 0 && branch.behind > 0 {
            return Some(self.render_diverged_banner(cx).into_any_element());
        }
        None
    }

    fn render_conflict_banner(&self, files: &[String], cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let title = format!("Conflicts ({})", files.len());
        let list = v_flex().children(files.iter().enumerate().map(|(index, file)| {
            let path = file.clone();
            list_row(("git-conflict-file", index), false, cx)
                .h(px(26.))
                .tooltip(|window, cx| gpui_kit::component::tooltip::Tooltip::new("Resolve this file").build(window, cx))
                .child(div().min_w_0().truncate().child(file.clone()))
                .on_click(cx.listener(move |this, _, _, cx| this.open_conflict(path.clone(), cx)))
        }));
        banner_card(cx)
            .child(banner_title("warning", theme::palette(cx).red, title))
            .child(list)
            .child(
                h_flex()
                    .flex_wrap()
                    .gap_2()
                    .child(Button::new("git-resolve-agent").primary().h(CONTROL_HEIGHT).label("Resolve with an agent").on_click(cx.listener(|this, _, _, cx| this.resolve_with_agent(cx))))
                    .child(Button::new("git-abort").outline().h(CONTROL_HEIGHT).label("Abort merge").disabled(self.busy).on_click(cx.listener(|this, _, window, cx| this.confirm_abort(window, cx)))),
            )
    }

    fn render_login_banner(&self, message: String, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        banner_card(cx)
            .child(banner_title("warning", theme::palette(cx).amber, message))
            .child(Button::new("git-open-terminal").outline().h(CONTROL_HEIGHT).label("Open terminal here").on_click(cx.listener(|this, _, _, cx| {
                if let Some(folder) = this.top() {
                    cx.emit(crate::GitPanelEvent::OpenTerminal { folder });
                }
            })))
    }

    fn render_continue_banner(&self, kind: InProgress, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let name = if kind == InProgress::Rebase { "Rebase" } else { "Merge" };
        banner_card(cx)
            .child(banner_title("check-circle", theme::palette(cx).green, format!("{name} in progress: no conflicts left")))
            .child(
                h_flex()
                    .flex_wrap()
                    .gap_2()
                    .child(Button::new("git-continue").primary().h(CONTROL_HEIGHT).label(format!("Continue {}", name.to_lowercase())).disabled(self.busy).on_click(cx.listener(|this, _, window, cx| this.continue_in_progress(window, cx))))
                    .child(Button::new("git-abort").outline().h(CONTROL_HEIGHT).label(format!("Abort {}", name.to_lowercase())).disabled(self.busy).on_click(cx.listener(|this, _, window, cx| this.confirm_abort(window, cx)))),
            )
    }

    fn render_diverged_banner(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        banner_card(cx)
            .child(banner_title("warning", theme::palette(cx).amber, "Branch and origin both have new commits"))
            .child(Button::new("git-merge-origin").outline().h(CONTROL_HEIGHT).label("Merge from origin").disabled(self.busy).on_click(cx.listener(|this, _, window, cx| this.merge_from_origin(window, cx))))
    }
}

fn banner_card(cx: &App) -> Div {
    let palette = theme::palette(cx);
    v_flex().flex_none().m_2().p_2().gap_2().rounded(ui::kit::tokens::radius_2xl()).border_1().border_color(palette.line).bg(palette.raised)
}

fn banner_title(icon: &'static str, color: Hsla, title: impl Into<SharedString>) -> Div {
    h_flex().gap_2().items_center().child(ui::mirai_icon(icon).flex_none().text_color(color)).child(div().flex_1().min_w_0().text_sm().font_weight(FontWeight::MEDIUM).child(title.into()))
}
