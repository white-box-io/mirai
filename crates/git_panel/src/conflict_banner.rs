//! Banners above the file list: merge conflicts, a merge ready to finish, branches that diverged.

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{ActiveTheme as _, Disableable as _, h_flex, v_flex};
use gpui_kit::*;

use crate::git_ops::InProgress;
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
        let theme = cx.theme().clone();
        let title = format!("Conflicts ({})", files.len());
        let list = v_flex().gap_0p5().children(files.iter().enumerate().map(|(index, file)| {
            let path = file.clone();
            div()
                .id(("git-conflict-file", index))
                .px_1()
                .truncate()
                .text_xs()
                .text_color(theme.foreground)
                .cursor_pointer()
                .rounded(theme.radius)
                .hover(|style| style.bg(theme.foreground.opacity(0.08)))
                .tooltip(|window, cx| gpui_kit::component::tooltip::Tooltip::new("Resolve this file").build(window, cx))
                .child(file.clone())
                .on_click(cx.listener(move |this, _, _, cx| this.open_conflict(path.clone(), cx)))
        }));
        v_flex()
            .flex_none()
            .m_2()
            .p_2()
            .gap_2()
            .rounded(theme.radius)
            .border_1()
            .border_color(theme.danger)
            .bg(theme.danger.opacity(0.12))
            .child(h_flex().gap_2().items_center().child(ui::mirai_icon("alert").text_color(theme.danger)).child(div().text_sm().font_weight(FontWeight::SEMIBOLD).text_color(theme.danger).child(title)))
            .child(list)
            .child(
                h_flex()
                    .gap_2()
                    .child(Button::new("git-resolve-agent").primary().label("Resolve with an agent").on_click(cx.listener(|this, _, _, cx| this.resolve_with_agent(cx))))
                    .child(Button::new("git-abort").outline().label("Abort merge").disabled(self.busy).on_click(cx.listener(|this, _, window, cx| this.confirm_abort(window, cx)))),
            )
    }

    fn render_login_banner(&self, message: String, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme().clone();
        v_flex()
            .flex_none()
            .m_2()
            .p_2()
            .gap_2()
            .rounded(theme.radius)
            .border_1()
            .border_color(theme.warning)
            .bg(theme.warning.opacity(0.1))
            .child(div().text_sm().child(message))
            .child(Button::new("git-open-terminal").outline().label("Open terminal here").on_click(cx.listener(|this, _, _, cx| {
                if let Some(folder) = this.top() {
                    cx.emit(crate::GitPanelEvent::OpenTerminal { folder });
                }
            })))
    }

    fn render_continue_banner(&self, kind: InProgress, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme().clone();
        let name = if kind == InProgress::Rebase { "Rebase" } else { "Merge" };
        v_flex()
            .flex_none()
            .m_2()
            .p_2()
            .gap_2()
            .rounded(theme.radius)
            .border_1()
            .border_color(theme.success)
            .bg(theme.success.opacity(0.1))
            .child(div().text_sm().font_weight(FontWeight::SEMIBOLD).child(format!("{name} in progress: no conflicts left")))
            .child(
                h_flex()
                    .gap_2()
                    .child(Button::new("git-continue").primary().label(format!("Continue {}", name.to_lowercase())).disabled(self.busy).on_click(cx.listener(|this, _, window, cx| this.continue_in_progress(window, cx))))
                    .child(Button::new("git-abort").outline().label(format!("Abort {}", name.to_lowercase())).disabled(self.busy).on_click(cx.listener(|this, _, window, cx| this.confirm_abort(window, cx)))),
            )
    }

    fn render_diverged_banner(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme().clone();
        v_flex()
            .flex_none()
            .m_2()
            .p_2()
            .gap_2()
            .rounded(theme.radius)
            .border_1()
            .border_color(theme.warning)
            .bg(theme.warning.opacity(0.1))
            .child(div().text_sm().font_weight(FontWeight::SEMIBOLD).child("Branch and origin both have new commits"))
            .child(Button::new("git-merge-origin").outline().label("Merge from origin").disabled(self.busy).on_click(cx.listener(|this, _, window, cx| this.merge_from_origin(window, cx))))
    }
}
